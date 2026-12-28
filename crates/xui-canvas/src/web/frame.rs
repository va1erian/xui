#![forbid(unsafe_code)]

//! The frame of a floating window: its caption, its place, and moving it.

use std::cell::Cell;
use std::rc::Rc;

use wasm_bindgen::JsCast;
use web_sys::{HtmlElement, PointerEvent};
use xui_core::backend::{BackendError, PlatformSpec};

use super::Page;
use super::dom::{self, Listener};
use super::window::PageWindow;

/// How far each floating window opens from the one before.
const STEP: u64 = 28;
/// How many open before the first place is taken again.
const STEPS: u64 = 8;

/// Makes the caption of a floating window: the bar, its title and its button.
pub(super) fn caption(text: &str) -> Result<(HtmlElement, HtmlElement, HtmlElement), BackendError> {
    let bar: HtmlElement = dom::element("div", "xui-caption")?;
    let title: HtmlElement = dom::element("span", "xui-title")?;
    let close: HtmlElement = dom::element("button", "xui-close")?;
    title.set_text_content(Some(text));
    close.set_text_content(Some("\u{d7}"));
    // The Tab key is the app's.
    let _ = close.set_attribute("tabindex", "-1");
    let _ = close.set_attribute("aria-label", "Close");
    dom::append(&bar, &title)?;
    dom::append(&bar, &close)?;
    Ok((bar, title, close))
}

/// Places a floating window, whose area gets the size that `spec` asks for as far
/// as the page has room.
pub(super) fn place_float(
    frame: &HtmlElement,
    area: &HtmlElement,
    spec: &PlatformSpec,
    number: u64,
) {
    let at = 24 + number % STEPS * STEP;
    let set = |element: &HtmlElement, name: &str, value: String| {
        let _ = element.style().set_property(name, &value);
    };
    set(frame, "left", format!("{at}px"));
    set(frame, "top", format!("{at}px"));
    // The caption and the border come on top of the area.
    let (width, height) = (spec.width.0 + 2.0, spec.height.0 + 34.0);
    set(
        frame,
        "width",
        format!("min({width}px, calc(100vw - {at}px))"),
    );
    set(
        frame,
        "height",
        format!("min({height}px, calc(100vh - {at}px))"),
    );
    set(frame, "box-sizing", "border-box".into());
    set(area, "min-width", "0".into());
}

/// Lets the user move `window` by its caption `bar`.
pub(super) fn movable(
    page: &Rc<Page>,
    window: &Rc<PageWindow>,
    bar: &HtmlElement,
) -> Vec<Listener> {
    // Where in the window it is held.
    let held: Rc<Cell<Option<(f64, f64)>>> = Rc::default();
    let in_page = Rc::downgrade(page);
    let (page, raw, frame) = (Rc::downgrade(page), window.id.raw(), window.frame.clone());
    let (hold, grip) = (held.clone(), bar.clone());
    let down = Listener::new(bar, "pointerdown", move |event: PointerEvent| {
        if let Some(page) = page.upgrade() {
            page.activate(Some(raw));
            if let Some(window) = page.window(raw) {
                window.raise(&page);
            }
        }
        let on_button = event
            .target()
            .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
            .is_some_and(|target| target.class_name() == "xui-close");
        if event.button() != 0 || on_button {
            return;
        }
        event.prevent_default();
        let place = frame.get_bounding_client_rect();
        let from = |at: i32, edge: f64| f64::from(at) - edge;
        hold.set(Some((
            from(event.client_x(), place.left()),
            from(event.client_y(), place.top()),
        )));
        let _ = grip.set_pointer_capture(event.pointer_id());
    });
    let (hold, moving) = (held.clone(), Rc::downgrade(window));
    // A press on the bar or its button would take the keyboard from the hidden field.
    let kept = Listener::new(bar, "mousedown", |event: web_sys::MouseEvent| {
        event.prevent_default();
    });
    let moved = Listener::new(bar, "pointermove", move |event: PointerEvent| {
        let Some((x, y)) = hold.get() else {
            return;
        };
        // The caption never leaves the page, or it could not be held again.
        let room = dom::document()
            .ok()
            .and_then(|page| page.document_element());
        let (width, height) =
            room.map_or((0, 0), |root| (root.client_width(), root.client_height()));
        // On the grid of the display, so that nothing in it is blurred.
        let scale = dom::scale();
        let snap = |edge: f64| (edge * scale).round() / scale;
        let left = snap(f64::from(event.client_x().clamp(0, width)) - x);
        let top = snap((f64::from(event.client_y().clamp(0, height)) - y).max(0.0));
        let Some(window) = moving.upgrade() else {
            return;
        };
        let _ = (window.frame.style()).set_property("left", &format!("{left}px"));
        let _ = (window.frame.style()).set_property("top", &format!("{top}px"));
        window.align();
        // The canvases of nodes are to follow the grid, too.
        if let Some(page) = in_page.upgrade() {
            page.ask_for_frame();
        }
    });
    let let_go = |kind| {
        let hold = held.clone();
        Listener::new(bar, kind, move |_: PointerEvent| hold.set(None))
    };
    vec![
        kept,
        down,
        moved,
        let_go("pointerup"),
        let_go("pointercancel"),
    ]
}
