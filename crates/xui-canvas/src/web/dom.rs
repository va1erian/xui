#![forbid(unsafe_code)]

//! Small helpers over the page: elements, listeners that end with their owner, and
//! the style of floating windows.

use wasm_bindgen::convert::FromWasmAbi;
use wasm_bindgen::prelude::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Document, Element, EventTarget};
use xui_core::Theme;
use xui_core::backend::BackendError;
use xui_core::color::Color;

use super::USUAL_DPI;

/// How windows look. The colours follow the theme through [`paint_frames`].
const STYLE: &str = "
.xui-window { position: fixed; display: flex; flex-direction: column; overflow: hidden;
  background: var(--xui-back); user-select: none; -webkit-user-select: none; }
.xui-window[inert] { filter: brightness(.8); }
.xui-page { inset: 0; }
.xui-float { border: 1px solid var(--xui-line); border-radius: 6px;
  box-shadow: 0 10px 40px rgba(0, 0, 0, .45); max-width: 100vw; max-height: 100vh; }
.xui-sizable { resize: both; min-width: 200px; min-height: 120px; }
.xui-caption { flex: none; display: flex; align-items: center; height: 32px;
  padding-left: 12px; font: 13px system-ui, sans-serif; color: var(--xui-ink);
  background: var(--xui-bar); touch-action: none; cursor: default; }
.xui-title { flex: 1; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
.xui-close { flex: none; width: 44px; height: 32px; border: 0; background: none;
  color: inherit; font: 18px/1 system-ui, sans-serif; }
.xui-close:hover { background: #c42b1c; color: #fff; }
.xui-area { flex: 1; position: relative; min-height: 0; overflow: hidden; }
.xui-area canvas { position: absolute; left: 0; top: 0; display: block; }
.xui-area canvas[hidden] { display: none; }
.xui-ui { touch-action: none; }
.xui-node { pointer-events: none; }
.xui-keys { position: fixed; left: 0; top: 0; width: 1px; height: 1em; padding: 0; border: 0;
  outline: 0; opacity: 0; resize: none; overflow: hidden; z-index: -1; }
";

/// Turns what the browser threw at `doing` into an error.
pub(super) fn failed(doing: &'static str) -> impl Fn(JsValue) -> BackendError {
    move |error| BackendError::Other(format!("{doing}: {error:?}"))
}

pub(super) fn document() -> Result<Document, BackendError> {
    web_sys::window()
        .and_then(|window| window.document())
        .ok_or(BackendError::Unsupported("a window outside a web page"))
}

/// Makes a `tag` element with the class `class`.
pub(super) fn element<E: JsCast>(tag: &str, class: &str) -> Result<E, BackendError> {
    let made = document()?.create_element(tag).map_err(failed("element"))?;
    made.set_class_name(class);
    made.dyn_into()
        .map_err(|_| BackendError::CreateFailed("element"))
}

/// Puts `child` at the end of `parent`.
pub(super) fn append(parent: &Element, child: &Element) -> Result<(), BackendError> {
    let added = parent.append_child(child).map_err(failed("append"));
    added.map(|_| ())
}

/// Puts `child` at the end of the page.
pub(super) fn append_to_page(child: &Element) -> Result<(), BackendError> {
    let body = document()?.body();
    let body = body.ok_or(BackendError::CreateFailed("body"))?;
    append(&body, child)
}

/// Adds the style of windows, and returns the element that holds it.
pub(super) fn add_style() -> Result<Element, BackendError> {
    let style: Element = element("style", "")?;
    style.set_text_content(Some(STYLE));
    append_to_page(&style)?;
    Ok(style)
}

/// Gives the frames of windows the colours of `theme`.
pub(super) fn paint_frames(theme: &Theme) {
    let root = document().ok().and_then(|page| page.document_element());
    let Some(root) = root.and_then(|root| root.dyn_into::<web_sys::HtmlElement>().ok()) else {
        return;
    };
    let css = |c: Color| format!("rgb({}, {}, {})", c.r, c.g, c.b);
    for (name, color) in [
        ("--xui-back", theme.background),
        ("--xui-bar", theme.surface),
        ("--xui-line", theme.border),
        ("--xui-ink", theme.text),
    ] {
        let _ = root.style().set_property(name, &css(color));
    }
}

/// Device pixels for each pixel of the style sheet: the display's scale and the
/// zoom of the page.
pub(super) fn scale() -> f64 {
    raw_scale().clamp(0.25, 8.0)
}

/// [`scale`] as the browser says it, for asking about it.
pub(super) fn raw_scale() -> f64 {
    web_sys::window().map_or(1.0, |window| window.device_pixel_ratio())
}

/// The dots-per-inch that [`scale`] stands for.
pub(super) fn dpi() -> u32 {
    (USUAL_DPI * scale()).round() as u32
}

/// The theme that the system prefers.
pub(super) fn theme() -> Theme {
    if media("(prefers-color-scheme: dark)") {
        Theme::dark()
    } else {
        Theme::light()
    }
}

/// Whether the media query `query` holds.
pub(super) fn media(query: &str) -> bool {
    let found = web_sys::window().and_then(|window| window.match_media(query).ok().flatten());
    found.is_some_and(|found| found.matches())
}

/// A listener that ends when it is dropped, which may be while it runs.
pub(super) struct Listener {
    target: EventTarget,
    kind: &'static str,
    heard: JsValue,
    _keep: Box<dyn std::any::Any>,
}

impl Listener {
    /// Calls `heard` for every event `kind` of `target`.
    pub(super) fn new<E: FromWasmAbi + JsCast + 'static>(
        target: &EventTarget,
        kind: &'static str,
        heard: impl Fn(E) + 'static,
    ) -> Listener {
        let closure = Closure::<dyn Fn(E)>::new(heard);
        let function = closure.as_ref().clone();
        // A browser refuses only what is no function.
        let _ = target.add_event_listener_with_callback(kind, function.unchecked_ref());
        Listener {
            target: target.clone(),
            kind,
            heard: function,
            _keep: Box::new(closure),
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let heard = self.heard.unchecked_ref();
        let _ = self
            .target
            .remove_event_listener_with_callback(self.kind, heard);
    }
}
