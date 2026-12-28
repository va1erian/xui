#![forbid(unsafe_code)]

//! The pointer over a window: moves, buttons, the wheel and the pointer's shape.
//!
//! A mouse button is told by `mousedown` and `mouseup`: pointer events do not come for
//! a second button while one is down, nor count clicks. A finger or a pen is told by
//! pointer events, as the mouse events that a browser makes up for them come too
//! late, and not at all for a drag.

use std::rc::Rc;

use wasm_bindgen::JsCast;
use web_sys::{MouseEvent, PointerEvent, WheelEvent};
use xui_core::backend::{Backend, Cursor, Event};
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

/// How long after a tap, in milliseconds, and how far from it, in pixels of the style
/// sheet, another makes it a double one: the usual ones of Windows, but with the
/// room that a finger needs.
const DOUBLE_TAP: (f64, f64) = (500.0, 24.0);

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
        on("pointerdown", down),
        on("mousedown", |page, window, event| {
            // Otherwise the hidden field loses the keyboard, and a middle click scrolls.
            event.prevent_default();
            // The browser counts the clicks as the user has set them up. Every second
            // one is a double click, as in Windows.
            let count = event.detail();
            press(page, window, event, count > 0 && count % 2 == 0);
        }),
        on("pointerup", up),
        on("pointercancel", |page, _, event| {
            if !another(event) {
                page.inner.release_capture();
                page.ask_for_frame();
            }
        }),
        on("mouseup", release),
        on("pointermove", movement),
        on("pointerleave", |page, window, event| {
            if !another(event) {
                page.inject(window.id, Event::MouseLeave);
            }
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
fn grab(page: &Page, window: &PageWindow, event: &PointerEvent) {
    let _ = window.canvas.set_pointer_capture(event.pointer_id());
    track(window, event);
    window.raise(page);
    page.activate(Some(window.id.raw()));
}

/// Whether `event` is of a finger that came after the first, which alone counts.
fn another(event: &MouseEvent) -> bool {
    touch(event).is_some_and(|pointer| !pointer.is_primary())
}

/// `event` if it is of a finger or a pen.
fn touch(event: &MouseEvent) -> Option<&PointerEvent> {
    let event = event.dyn_ref::<PointerEvent>()?;
    (event.pointer_type() != "mouse").then_some(event)
}

fn down(page: &Page, window: &PageWindow, event: &MouseEvent) {
    let Some(pointer) = event.dyn_ref::<PointerEvent>() else {
        return;
    };
    if touch(event).is_none() {
        grab(page, window, pointer);
        return;
    }
    // Then the browser makes no mouse events of it.
    event.prevent_default();
    if another(event) {
        return;
    }
    grab(page, window, pointer);
    let (now, at) = (event.time_stamp(), window.pointer.get());
    let double = window.tapped.get().is_some_and(|(before, from)| {
        let far = f64::from((at.0 - from.0).abs().max((at.1 - from.1).abs()));
        now - before <= DOUBLE_TAP.0 && far <= DOUBLE_TAP.1 * dom::scale()
    });
    window.tapped.set((!double).then_some((now, at)));
    press(page, window, event, double);
}

fn up(page: &Page, window: &PageWindow, event: &MouseEvent) {
    if another(event) {
        return;
    }
    track(window, event);
    if touch(event).is_some() {
        release(page, window, event);
    }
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

fn press(page: &Page, window: &PageWindow, event: &MouseEvent, double: bool) {
    let Some(button) = button(event) else {
        return;
    };
    let ((x, y), modifiers) = (window.pointer.get(), modifiers(event));
    let pressed = if double {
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
    page.point(window.id, pressed);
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
    page.point(window.id, released);
    page.show_cursor(window, x, y);
}

fn movement(page: &Page, window: &PageWindow, event: &MouseEvent) {
    if another(event) {
        return;
    }
    if let Some(locked) = page.lock.holder() {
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
            page.point(window.id, turned);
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
}
