#![forbid(unsafe_code)]

//! The pointer over a window: moves, buttons, the wheel, the pointer's shape and
//! its lock.

use std::rc::Rc;

use wasm_bindgen::JsCast;
use web_sys::{MouseEvent, PointerEvent, WheelEvent};
use xui_core::backend::{Cursor, Event, WidgetId, WindowId};
use xui_core::message::MouseButton;

use super::Page;
use super::dom::{self, Listener};
use super::keyboard::modifiers;
use super::translate::whole_turns;
use super::window::PageWindow;

/// What a notch of the wheel is worth, as `WHEEL_DELTA` in the Windows SDK's
/// `WinUser.h`, which the portable event counts in.
const NOTCH: f64 = 120.0;
/// The pixels that Chromium scrolls for a notch of the wheel.
const NOTCH_PIXELS: f64 = 100.0;
/// The lines that a browser which counts in lines scrolls for a notch.
const NOTCH_LINES: f64 = 3.0;
/// Keeps a place that is whole but for the arithmetic from the pixel before.
const ROUNDING: f64 = 1e-3;

/// Listens to the pointer over `window`.
pub(super) fn listen(page: &Rc<Page>, window: &Rc<PageWindow>) -> Vec<Listener> {
    let on = |kind, heard: fn(&Page, &PageWindow, &MouseEvent)| {
        let canvas = window.canvas.clone();
        let (page, window) = (Rc::downgrade(page), Rc::downgrade(window));
        Listener::new(&canvas, kind, move |event: MouseEvent| {
            if let (Some(page), Some(window)) = (page.upgrade(), window.upgrade()) {
                heard(&page, &window, &event);
            }
        })
    };
    vec![
        on("pointerdown", grab),
        on("mousedown", press),
        on("pointerup", |_, window, event| {
            track(window, event);
        }),
        on("mouseup", release),
        on("pointermove", movement),
        on("pointerleave", |page, window, _| {
            page.inject(window.id, Event::MouseLeave);
        }),
        on("wheel", wheel),
        on("contextmenu", |_, _, event| event.prevent_default()),
    ]
}

/// Where `event` is, in the window's device pixels.
fn place(window: &PageWindow, event: &MouseEvent) -> (i32, i32) {
    let (scale, bounds) = (dom::scale(), window.canvas.get_bounding_client_rect());
    // Read by name: the binding drops the fraction, and a pixel of the style sheet
    // is several of a fine display.
    let at = |name: &str, edge: f64| {
        let value = js_sys::Reflect::get(event, &name.into()).ok();
        let value = value.and_then(|value| value.as_f64()).unwrap_or(edge);
        ((value - edge) * scale + ROUNDING).floor() as i32
    };
    (at("clientX", bounds.left()), at("clientY", bounds.top()))
}

/// Remembers where the pointer is. Only pointer events have the fraction of a
/// pixel, and one comes before each mouse event.
fn track(window: &PageWindow, event: &MouseEvent) -> (i32, i32) {
    let at = place(window, event);
    window.pointer.set(at);
    at
}

/// Keeps the pointer with the window while a button is down, and gives the window
/// the keyboard.
fn grab(page: &Page, window: &PageWindow, event: &MouseEvent) {
    if let Some(event) = event.dyn_ref::<PointerEvent>() {
        let _ = window.canvas.set_pointer_capture(event.pointer_id());
    }
    track(window, event);
    window.raise();
    page.activate(Some(window.id.raw()));
}

fn button(event: &MouseEvent) -> Option<MouseButton> {
    // The numbers of `MouseEvent.button` in the UI Events specification.
    Some(match event.button() {
        0 => MouseButton::Left,
        1 => MouseButton::Middle,
        2 => MouseButton::Right,
        3 => MouseButton::X1,
        4 => MouseButton::X2,
        _ => return None,
    })
}

fn press(page: &Page, window: &PageWindow, event: &MouseEvent) {
    // Otherwise the hidden field loses the keyboard, and a middle click scrolls.
    event.prevent_default();
    let Some(button) = button(event) else {
        return;
    };
    let ((x, y), modifiers) = (window.pointer.get(), modifiers(event));
    // The browser counts the clicks as the user has set them up. Every second one is
    // a double click, as in Windows.
    let count = event.detail();
    let pressed = if count > 0 && count % 2 == 0 {
        Event::MouseDoubleClick {
            x,
            y,
            button,
            modifiers,
        }
    } else {
        Event::MouseDown {
            x,
            y,
            button,
            modifiers,
        }
    };
    page.inject(window.id, pressed);
}

fn release(page: &Page, window: &PageWindow, event: &MouseEvent) {
    let Some(button) = button(event) else {
        return;
    };
    let ((x, y), modifiers) = (window.pointer.get(), modifiers(event));
    let released = Event::MouseUp {
        x,
        y,
        button,
        modifiers,
    };
    page.inject(window.id, released);
    page.show_cursor(window, x, y);
}

fn movement(page: &Page, window: &PageWindow, event: &MouseEvent) {
    if let Some(locked) = page.locked.get() {
        let scale = dom::scale();
        let pixels = |by: i32| (f64::from(by) * scale).round() as i32;
        let (dx, dy) = (pixels(event.movement_x()), pixels(event.movement_y()));
        page.inner
            .deliver(window.id, locked, &Event::PointerDelta { dx, dy });
        page.ask_for_frame();
        return;
    }
    let ((x, y), modifiers) = (track(window, event), modifiers(event));
    page.inject(window.id, Event::MouseMove { x, y, modifiers });
    page.show_cursor(window, x, y);
}

fn wheel(page: &Page, window: &PageWindow, event: &MouseEvent) {
    let Some(event) = event.dyn_ref::<WheelEvent>() else {
        return;
    };
    // The page itself would scroll, or zoom with Ctrl held.
    event.prevent_default();
    let notches = |by: f64| match event.delta_mode() {
        WheelEvent::DOM_DELTA_LINE => by / NOTCH_LINES,
        WheelEvent::DOM_DELTA_PAGE => by,
        _ => by / NOTCH_PIXELS,
    };
    let (kept_x, kept_y) = window.turned.get();
    // Down is positive in a page and negative in the portable event.
    let across = kept_x + notches(event.delta_x()) * NOTCH;
    let up = kept_y - notches(event.delta_y()) * NOTCH;
    let ((across, rest_x), (up, rest_y)) = (whole_turns(across), whole_turns(up));
    window.turned.set((rest_x, rest_y));
    let ((x, y), modifiers) = (place(window, event), modifiers(event));
    for (delta, horizontal) in [(up, false), (across, true)] {
        if delta != 0 {
            let turned = Event::MouseWheel {
                delta,
                horizontal,
                x,
                y,
                modifiers,
            };
            page.inject(window.id, turned);
        }
    }
}

impl Page {
    /// Shows the shape that the node under `(x, y)` asks for.
    fn show_cursor(&self, window: &PageWindow, x: i32, y: i32) {
        let target = self.inner.pointed(window.id, x, y);
        let cursor = target.and_then(|id| self.cursors.borrow().get(&id).copied());
        let name = match cursor.unwrap_or_default() {
            Cursor::Default => "default",
            Cursor::Hand => "pointer",
            Cursor::Text => "text",
            Cursor::SizeHorizontal => "ew-resize",
            Cursor::SizeVertical => "ns-resize",
            Cursor::SizeNwSe => "nwse-resize",
            Cursor::SizeNeSw => "nesw-resize",
            Cursor::Busy => "wait",
        };
        let _ = window.canvas.style().set_property("cursor", name);
    }

    /// Locks the pointer for `id`, which the browser grants while a click is
    /// handled.
    pub(super) fn lock_pointer(&self, id: WidgetId) {
        let place = self.inner.surface_place(id);
        let window = place.and_then(|(window, _, _)| self.window(window.raw()));
        if let Some(window) = window {
            window.canvas.request_pointer_lock();
            self.locked.set(Some(id));
        }
    }

    /// Gives the pointer back, as the node asks.
    pub(super) fn unlock_pointer(&self) {
        if self.locked.take().is_some()
            && let Ok(document) = dom::document()
        {
            document.exit_pointer_lock();
        }
    }

    /// The browser says that the lock came or went. When it went without the node
    /// asking, as with Escape, the node is told.
    pub(super) fn lock_changed(&self) {
        let held = dom::document().is_ok_and(|page| page.pointer_lock_element().is_some());
        if held {
            return;
        }
        let lost = self.locked.take();
        let window = lost.and_then(|id| Some((id, self.inner.surface_place(id)?.0)));
        if let Some((id, window)) = window {
            self.lost_lock(window, id);
        }
    }

    fn lost_lock(&self, window: WindowId, id: WidgetId) {
        self.inner.deliver(window, id, &Event::PointerLockLost);
        self.ask_for_frame();
    }
}
