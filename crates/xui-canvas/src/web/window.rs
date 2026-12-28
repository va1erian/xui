#![forbid(unsafe_code)]

//! One window of the page: the canvas it is painted on, the frame around it when it
//! floats, and following its size.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use wasm_bindgen::prelude::Closure;
use wasm_bindgen::{Clamped, JsCast};
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, HtmlElement, ImageData};
use web_sys::{ResizeObserver, ResizeObserverEntry};
use xui_core::backend::{BackendError, Event, PlatformSpec, WindowId};
use xui_core::geometry::Rect;

use super::dom::{self, Listener};
use super::frame::{caption, movable, place_float};
use super::{Page, pointer};
use crate::{OffscreenBackend, PresentedFrame};

/// A window.
pub(super) struct PageWindow {
    pub(super) id: WindowId,
    /// The outermost element.
    pub(super) frame: HtmlElement,
    /// Its place in the pile of floating windows; the highest is on top.
    pub(super) over: Cell<u32>,
    /// What holds the canvas and the canvases of nodes.
    area: HtmlElement,
    pub(super) canvas: HtmlCanvasElement,
    context: CanvasRenderingContext2d,
    title: Option<HtmlElement>,
    listeners: RefCell<Vec<Listener>>,
    follower: RefCell<Option<Follower>>,
    /// Where the pointer was last, in the window's device pixels.
    pub(super) pointer: Cell<(i32, i32)>,
    /// When and where a finger or a pen last touched it, to tell a double tap.
    pub(super) tapped: Cell<Option<(f64, (i32, i32))>>,
    /// Counts what moves its canvases against the display's pixels though their
    /// place in the window is the same.
    pub(super) shifts: Cell<u32>,
    /// The part of a turn of the wheel that was too small to tell.
    pub(super) turned: Cell<(f64, f64)>,
}

/// What reports the size of a window's area.
struct Follower {
    observer: ResizeObserver,
    _changed: Closure<dyn Fn(js_sys::Array)>,
}

impl Drop for Follower {
    fn drop(&mut self) {
        self.observer.disconnect();
    }
}

impl Drop for PageWindow {
    fn drop(&mut self) {
        self.frame.remove();
    }
}

impl PageWindow {
    /// Puts the window `id` in the page: over all of it if it is the first.
    pub(super) fn open(
        page: &Rc<Page>,
        id: WindowId,
        spec: &PlatformSpec,
        first: bool,
    ) -> Result<Rc<PageWindow>, BackendError> {
        let kind = match (first, spec.resizable) {
            (true, _) => "xui-window xui-page",
            (false, true) => "xui-window xui-float xui-sizable",
            (false, false) => "xui-window xui-float",
        };
        let frame: HtmlElement = dom::element("div", kind)?;
        let area: HtmlElement = dom::element("div", "xui-area")?;
        let canvas: HtmlCanvasElement = dom::element("canvas", "xui-ui")?;
        let context = canvas
            .get_context("2d")
            .map_err(dom::failed("canvas"))?
            .and_then(|context| context.dyn_into().ok())
            .ok_or(BackendError::CreateFailed("canvas"))?;
        let caption = (!first).then(|| caption(&spec.title)).transpose()?;
        if let Some((bar, _, _)) = &caption {
            dom::append(&frame, bar)?;
        }
        dom::append(&frame, &area)?;
        dom::append(&area, &canvas)?;
        if first {
            if let Ok(document) = dom::document() {
                document.set_title(&spec.title);
            }
        } else {
            place_float(&frame, &area, spec, id.raw());
        }
        dom::append_to_page(&frame)?;
        let window = Rc::new(PageWindow {
            id,
            frame,
            over: Cell::new(0),
            area,
            canvas,
            context,
            title: caption.as_ref().map(|(_, title, _)| title.clone()),
            listeners: RefCell::default(),
            follower: RefCell::default(),
            pointer: Cell::default(),
            tapped: Cell::default(),
            shifts: Cell::default(),
            turned: Cell::default(),
        });
        let mut listeners = pointer::listen(page, &window);
        if let Some((bar, _, close)) = &caption {
            listeners.extend(movable(page, &window, bar));
            let (page, raw) = (Rc::downgrade(page), id);
            listeners.push(Listener::new(close, "click", move |_: web_sys::Event| {
                if let Some(page) = page.upgrade() {
                    page.inject(raw, Event::Close);
                }
            }));
        }
        *window.listeners.borrow_mut() = listeners;
        window.raise(page);
        window.follow(page)?;
        // It has a size once it is in the page.
        window.measure(page, None);
        Ok(window)
    }

    /// Replaces the title.
    pub(super) fn set_title(&self, text: &str) {
        match &self.title {
            Some(title) => title.set_text_content(Some(text)),
            None => {
                if let Ok(document) = dom::document() {
                    document.set_title(text);
                }
            }
        }
    }

    /// Makes the window deaf, as under a modal dialog.
    pub(super) fn set_enabled(&self, enabled: bool) {
        let _ = self.frame.toggle_attribute_with_force("inert", !enabled);
    }

    /// Puts the window over the others. The first stays under them all.
    pub(super) fn raise(&self, page: &Page) {
        // At 0 it has not been put anywhere yet.
        let on_top = self.over.get() > 0 && self.over.get() == page.top.get();
        if self.title.is_none() || on_top {
            return;
        }
        // It stays where it is in the page: an element that is moved loses the
        // pointer that is about to press it.
        self.over.set(page.top.get() + 1);
        page.top.set(self.over.get());
        let _ = (self.frame.style()).set_property("z-index", &self.over.get().to_string());
    }

    /// Follows the area's size, in the display's own pixels where the browser
    /// tells: only then is nothing blurred.
    fn follow(self: &Rc<PageWindow>, page: &Rc<Page>) -> Result<(), BackendError> {
        let (page, window) = (Rc::downgrade(page), Rc::downgrade(self));
        let changed = Closure::<dyn Fn(js_sys::Array)>::new(move |entries: js_sys::Array| {
            let entry = entries.get(0).dyn_into::<ResizeObserverEntry>();
            let (Some(page), Some(window), Ok(entry)) = (page.upgrade(), window.upgrade(), entry)
            else {
                return;
            };
            window.measure(&page, exact_size(&entry));
            // Its canvas is empty until it is painted, and the browser is about to
            // show it.
            page.present();
        });
        let observer = ResizeObserver::new(changed.as_ref().unchecked_ref())
            .map_err(dom::failed("the size of a window"))?;
        let exact = web_sys::ResizeObserverOptions::new();
        exact.set_box(web_sys::ResizeObserverBoxOptions::DevicePixelContentBox);
        let options: &wasm_bindgen::JsValue = exact.as_ref();
        // Safari does not know this box and throws.
        let observe = js_sys::Reflect::get(&observer, &"observe".into())
            .ok()
            .and_then(|observe| observe.dyn_into::<js_sys::Function>().ok());
        let exactly =
            observe.and_then(|observe| observe.call2(&observer, &self.area, options).ok());
        if exactly.is_none() {
            observer.observe(&self.area);
        }
        *self.follower.borrow_mut() = Some(Follower {
            observer,
            _changed: changed,
        });
        Ok(())
    }

    /// Takes over the size and the resolution that the window's area has now.
    /// `exact` is its size as the browser counts it, if it was asked.
    pub(super) fn measure(&self, page: &Page, exact: Option<(f64, f64)>) {
        let (scale, bounds) = (dom::scale(), self.area.get_bounding_client_rect());
        let counted = (bounds.width() * scale, bounds.height() * scale);
        // The browser knows how it rounded the edges. But it counts the pixels of
        // the display even where the page is shown at another scale, as in the
        // device view of developer tools.
        let near = |(width, height): &(f64, f64)| {
            (width - counted.0).abs() < 2.0 && (height - counted.1).abs() < 2.0
        };
        let size = exact.filter(near);
        let size = size.unwrap_or_else(|| (counted.0.round(), counted.1.round()));
        self.resize(page, size);
        self.align();
    }

    /// Puts the canvas on the grid of the display's pixels: between two of them it
    /// would be blurred.
    pub(super) fn align(&self) {
        self.shifts.set(self.shifts.get().wrapping_add(1));
        let (scale, bounds) = (dom::scale(), self.area.get_bounding_client_rect());
        let off = |edge: f64| ((edge * scale).round() - edge * scale) / scale;
        let style = self.canvas.style();
        let _ = style.set_property("left", &format!("{}px", off(bounds.left())));
        let _ = style.set_property("top", &format!("{}px", off(bounds.top())));
    }

    /// Gives the window `width` by `height` device pixels at the display's
    /// resolution, and tells it what changed.
    fn resize(&self, page: &Page, (width, height): (f64, f64)) {
        // A hidden page has no size; a canvas has a limit.
        let whole = |length: f64| length.clamp(1.0, 16_384.0) as u32;
        let size = (whole(width), whole(height));
        let dpi = dom::dpi();
        let before = xui_core::backend::Backend::client_rect(&page.inner, self.id);
        let old_dpi = page.inner.dpi_of(self.id);
        let same = (before.width(), before.height()) == (size.0 as i32, size.1 as i32);
        if same && old_dpi == dpi && (self.canvas.width(), self.canvas.height()) == size {
            return;
        }
        self.canvas.set_width(size.0);
        self.canvas.set_height(size.1);
        self.stretch(&self.canvas, size);
        page.inner.resize(self.id, size, dpi);
        if old_dpi != dpi {
            let suggested = Rect::default();
            page.inject(self.id, Event::DpiChanged { dpi, suggested });
        }
        let (width, height) = (size.0 as i32, size.1 as i32);
        page.inject(self.id, Event::Resize { width, height });
    }

    /// Shows `canvas`, which has `size` device pixels, in exactly these.
    fn stretch(&self, canvas: &HtmlCanvasElement, size: (u32, u32)) {
        let scale = dom::scale();
        let style = canvas.style();
        let _ = style.set_property("width", &format!("{}px", f64::from(size.0) / scale));
        let _ = style.set_property("height", &format!("{}px", f64::from(size.1) / scale));
    }

    /// Paints what changed since the last time.
    pub(super) fn present(&self, inner: &OffscreenBackend) {
        inner.present(self.id, |frame| {
            if !frame.damage.is_empty() {
                self.put(&frame);
            }
        });
    }

    fn put(&self, frame: &PresentedFrame<'_>) {
        let pixels = Clamped(frame.pixels);
        // It borrows the pixels, and is gone before they change.
        let Ok(image) =
            ImageData::new_with_u8_clamped_array_and_sh(pixels, frame.width, frame.height)
        else {
            return;
        };
        for area in frame.damage {
            let _ = self
                .context
                .put_image_data_with_dirty_x_and_dirty_y_and_dirty_width_and_dirty_height(
                    &image,
                    0.0,
                    0.0,
                    f64::from(area.left),
                    f64::from(area.top),
                    f64::from(area.width()),
                    f64::from(area.height()),
                );
        }
    }

    /// Puts the canvas of a node at `rect` of this window. Returns whether that
    /// emptied it, as another size does.
    pub(super) fn place(&self, canvas: &HtmlCanvasElement, rect: Rect, shown: bool) -> bool {
        if canvas.parent_element().as_ref() != Some(self.area.as_ref()) {
            let _ = dom::append(&self.area, canvas);
        }
        canvas.set_hidden(!shown);
        if !shown {
            return false;
        }
        let size = (rect.width().max(1) as u32, rect.height().max(1) as u32);
        // Setting it empties the canvas, even to what it is.
        let emptied = (canvas.width(), canvas.height()) != size;
        if emptied {
            canvas.set_width(size.0);
            canvas.set_height(size.1);
        }
        self.stretch(canvas, size);
        let scale = dom::scale();
        let bounds = self.area.get_bounding_client_rect();
        // On the same grid as the canvas of the window.
        let at = |edge: i32, area: f64| {
            let whole = (area * scale).round() + f64::from(edge);
            format!("{}px", whole / scale - area)
        };
        let _ = (canvas.style()).set_property("left", &at(rect.left, bounds.left()));
        let _ = (canvas.style()).set_property("top", &at(rect.top, bounds.top()));
        emptied
    }
}

/// The size of the area that changed as the browser counts it in device pixels.
fn exact_size(entry: &ResizeObserverEntry) -> Option<(f64, f64)> {
    // Read by name: the binding expects the property, which Safari lacks.
    let boxes = js_sys::Reflect::get(entry, &"devicePixelContentBoxSize".into()).ok()?;
    let first = boxes.dyn_into::<js_sys::Array>().ok()?.get(0);
    let size = first.dyn_into::<web_sys::ResizeObserverSize>().ok()?;
    Some((size.inline_size(), size.block_size()))
}
