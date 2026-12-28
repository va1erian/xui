#![forbid(unsafe_code)]

//! The keyboard: a hidden text field has the browser's focus for all windows, as
//! only a text field is given composed text (accents, input methods) and what is
//! pasted.
//!
//! Keys come from `keydown` and `keyup`, text from what the field was given. Ctrl+V
//! is held back until the browser hands over what is pasted, as the portable
//! clipboard is read at once.

use std::rc::Rc;

use wasm_bindgen::JsCast;
use web_sys::{ClipboardEvent, FocusOptions, HtmlTextAreaElement, InputEvent};
use web_sys::{KeyboardEvent, MouseEvent};
use xui_core::backend::{BackendError, Event, WindowId};
use xui_core::message::{Key, Modifiers};

use super::Page;
use super::dom::{self, Listener};
use super::translate::{types, virtual_key};

/// The number of any key that an input method takes, as the UI Events
/// specification lists it (`keyCode`, "Input Method Editor").
const TAKEN: u32 = 229;

/// The hidden field.
pub(super) struct Keyboard {
    field: HtmlTextAreaElement,
    _listeners: Vec<Listener>,
}

impl Drop for Keyboard {
    fn drop(&mut self) {
        self.field.remove();
    }
}

/// Whether the shortcuts of this computer are made with Command.
fn mac() -> bool {
    let platform = web_sys::window().and_then(|window| window.navigator().platform().ok());
    platform.is_some_and(|name| name.starts_with("Mac"))
}

/// The modifiers, where Command stands for Ctrl on a Mac.
fn portable(ctrl: bool, shift: bool, alt: bool, meta: bool) -> Modifiers {
    let command = meta && mac();
    Modifiers {
        ctrl: ctrl || command,
        shift,
        alt,
        win: meta && !command,
    }
}

/// The modifiers held during `event`.
pub(super) fn modifiers(event: &MouseEvent) -> Modifiers {
    portable(
        event.ctrl_key(),
        event.shift_key(),
        event.alt_key(),
        event.meta_key(),
    )
}

fn key_modifiers(event: &KeyboardEvent) -> Modifiers {
    portable(
        event.ctrl_key(),
        event.shift_key(),
        event.alt_key(),
        event.meta_key(),
    )
}

impl Keyboard {
    pub(super) fn new(page: &Rc<Page>) -> Result<Keyboard, BackendError> {
        let field: HtmlTextAreaElement = dom::element("textarea", "xui-keys")?;
        for (name, value) in [
            ("autocomplete", "off"),
            ("autocapitalize", "off"),
            ("spellcheck", "false"),
            ("aria-label", "Keyboard"),
        ] {
            let _ = field.set_attribute(name, value);
        }
        dom::append_to_page(&field)?;
        let on = Hearing {
            page,
            field: &field,
        };
        let mut listeners = vec![
            on.key("keydown", down),
            on.key("keyup", up),
            on.page("paste", |page, event: ClipboardEvent| {
                event.prevent_default();
                page.paste(&event);
            }),
            on.text("input", |page, field, event: InputEvent| {
                // What is still being composed changes until it is done.
                if !event.is_composing() {
                    page.type_in(field);
                }
            }),
            on.text("compositionend", |page, field, _: web_sys::Event| {
                page.type_in(field);
            }),
            on.page("blur", |page, _: web_sys::Event| {
                if let Some(raw) = page.active.get() {
                    page.tell_active(raw, false);
                }
            }),
            on.page("focus", |page, _: web_sys::Event| {
                if let Some(raw) = page.active.get() {
                    page.tell_active(raw, true);
                }
            }),
        ];
        let document = dom::document()?;
        let weak = Rc::downgrade(page);
        let changed = move |_: web_sys::Event| {
            if let Some(page) = weak.upgrade() {
                page.lock_changed();
            }
        };
        listeners.push(Listener::new(&document, "pointerlockchange", changed));
        let weak = Rc::downgrade(page);
        let refused = move |_: web_sys::Event| {
            if let Some(page) = weak.upgrade() {
                page.lock_refused();
            }
        };
        listeners.push(Listener::new(&document, "pointerlockerror", refused));
        Ok(Keyboard {
            field,
            _listeners: listeners,
        })
    }

    /// Gives the field the browser's focus.
    pub(super) fn focus(&self) {
        let still = FocusOptions::new();
        still.set_prevent_scroll(true);
        let _ = self.field.focus_with_options(&still);
    }
}

/// Makes the listeners of the field.
struct Hearing<'a> {
    page: &'a Rc<Page>,
    field: &'a HtmlTextAreaElement,
}

impl Hearing<'_> {
    fn page<E>(&self, kind: &'static str, heard: fn(&Page, E)) -> Listener
    where
        E: wasm_bindgen::convert::FromWasmAbi + JsCast + 'static,
    {
        let page = Rc::downgrade(self.page);
        Listener::new(self.field, kind, move |event: E| {
            if let Some(page) = page.upgrade() {
                heard(&page, event);
            }
        })
    }

    fn text<E>(&self, kind: &'static str, heard: fn(&Page, &HtmlTextAreaElement, E)) -> Listener
    where
        E: wasm_bindgen::convert::FromWasmAbi + JsCast + 'static,
    {
        let (page, field) = (Rc::downgrade(self.page), self.field.clone());
        Listener::new(self.field, kind, move |event: E| {
            if let Some(page) = page.upgrade() {
                heard(&page, &field, event);
            }
        })
    }

    fn key(&self, kind: &'static str, heard: fn(&Page, WindowId, &KeyboardEvent)) -> Listener {
        let page = Rc::downgrade(self.page);
        Listener::new(self.field, kind, move |event: KeyboardEvent| {
            let page = page.upgrade();
            let window = page.as_ref().and_then(|page| page.active.get());
            // Keys that an input method takes are not for the app. Safari ends the
            // composition before the key that does so, which has only this number.
            let taken = event.is_composing() || event.key_code() == TAKEN;
            if let (Some(page), Some(raw), false) = (page, window, taken) {
                heard(&page, WindowId::from_raw(raw), &event);
            }
        })
    }
}

/// Whether the browser answers this key with a `paste` event.
fn pastes(key: Option<Key>, modifiers: Modifiers) -> bool {
    let shift_insert = modifiers.shift && !modifiers.ctrl && key == Some(Key::INSERT);
    modifiers.ctrl && !modifiers.alt && key == Some(Key::V) || shift_insert
}

fn down(page: &Page, window: WindowId, event: &KeyboardEvent) {
    let name = event.key();
    let (key, modifiers) = (virtual_key(&name), key_modifiers(event));
    if pastes(key, modifiers) {
        return;
    }
    // AltGr is told as Ctrl and Alt by some systems. It types.
    let typing = types(&name)
        && (event.get_modifier_state("AltGraph")
            || !(modifiers.ctrl || modifiers.win || modifiers.alt && !mac()));
    let handled = key.is_some_and(|key| {
        let repeat = if event.repeat() { 2 } else { 1 };
        let system = false;
        page.inject(
            window,
            Event::KeyDown {
                key,
                modifiers,
                repeat,
                system,
            },
        )
    });
    // What types has to reach the field. Of the rest the browser keeps the
    // shortcuts that mean nothing here, such as zooming and its own tools.
    let own = key.is_some_and(|key| !modifiers.ctrl && key != Key::F11 && key != Key::F12);
    if !typing && (handled || own) {
        event.prevent_default();
    }
}

fn up(page: &Page, window: WindowId, event: &KeyboardEvent) {
    if let Some(key) = virtual_key(&event.key()) {
        let (modifiers, system) = (key_modifiers(event), false);
        page.inject(
            window,
            Event::KeyUp {
                key,
                modifiers,
                system,
            },
        );
    }
}

impl Page {
    /// Types what the field was given, and empties it.
    fn type_in(&self, field: &HtmlTextAreaElement) {
        let text = field.value();
        field.set_value("");
        let Some(raw) = self.active.get() else {
            return;
        };
        for character in text.chars().filter(|character| !character.is_control()) {
            self.inject(WindowId::from_raw(raw), Event::Char(character));
        }
    }

    /// Takes what is pasted, then lets the app see the key that asks for it.
    fn paste(&self, event: &ClipboardEvent) {
        let data = event.clipboard_data();
        let text = data.and_then(|data| data.get_data("text/plain").ok());
        *self.clipboard.borrow_mut() = text
            .filter(|text| !text.is_empty())
            .map(|text| text.replace("\r\n", "\n"));
        let Some(raw) = self.active.get() else {
            return;
        };
        let modifiers = Modifiers {
            ctrl: true,
            ..Modifiers::NONE
        };
        let (key, system) = (Key::V, false);
        let pressed = Event::KeyDown {
            key,
            modifiers,
            repeat: 1,
            system,
        };
        let released = Event::KeyUp {
            key,
            modifiers,
            system,
        };
        self.inject(WindowId::from_raw(raw), pressed);
        self.inject(WindowId::from_raw(raw), released);
    }

    /// Hands `text` to the clipboard of the computer, which a page may write to
    /// while a key or a click is handled.
    pub(super) fn copy(&self, text: &str) {
        *self.clipboard.borrow_mut() = Some(text.to_owned());
        let Some(window) = web_sys::window() else {
            return;
        };
        let navigator = window.navigator();
        // A page that is not served securely has none.
        let there = js_sys::Reflect::get(&navigator, &"clipboard".into());
        if !there.is_ok_and(|clipboard| clipboard.is_object()) {
            return;
        }
        let written = navigator.clipboard().write_text(text);
        if let Some(calls) = &*self.calls.borrow() {
            let _ = written.catch(&calls.refused);
        }
    }
}
