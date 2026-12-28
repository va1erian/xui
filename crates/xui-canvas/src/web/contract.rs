#![forbid(unsafe_code)]

//! The [`Backend`] contract over a web page. What is about nodes, text and painting
//! goes to the offscreen backend; what is about windows, time and the user's
//! computer is answered by the page.

use std::any::Any;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;
use xui_core::backend::{
    Backend, Cursor, Event, FontSpec, NativeSurface, NodeSpec, Painter, ParentRef, PlatformSpec,
    Result, TextLayout, TextMetrics, TextShaper, TextStyle, TimerId, Waker, WidgetId, WindowId,
};
use xui_core::image::Image;
use xui_core::router::WidgetHost;
use xui_core::{Rect, Theme};

use super::window::PageWindow;
use super::{Interval, NodeCanvas, WebBackend, dom, wake_window};
use crate::sys::page_canvas::PageCanvas;

impl WebBackend {
    /// Hands a call that changes what is seen on, and has it painted.
    fn changing<R>(&self, call: impl FnOnce(&crate::OffscreenBackend) -> R) -> R {
        let result = call(&self.page.inner);
        self.page.ask_for_frame();
        result
    }
}

impl Backend for WebBackend {
    fn run(&self) -> i32 {
        self.page.ask_for_frame();
        0
    }

    fn keep_running(&self, app: Rc<dyn Any>) -> bool {
        // An app that quit while it was built has no windows left.
        let running = !self.page.windows.borrow().is_empty();
        if running {
            *self.page.app.borrow_mut() = Some(app);
        }
        running
    }

    fn quit(&self, _code: i32) {
        let open: Vec<u64> = self.page.windows.borrow().keys().copied().collect();
        for raw in open {
            self.close_window(WindowId::from_raw(raw));
        }
        // Dropped once the call that asked, which is the app's own, has returned.
        let app = Cell::new(self.page.app.borrow_mut().take());
        let page = self.page.clone();
        let drop_app = Closure::once_into_js(move || {
            drop(app.take());
            page.leave();
        });
        if let Some(window) = web_sys::window() {
            let drop_app = drop_app.unchecked_ref();
            let _ = window.set_timeout_with_callback(drop_app);
        }
    }

    fn wake(&self, window: WindowId) {
        self.page.wake_soon(window.raw());
    }

    fn waker(&self, window: WindowId) -> Waker {
        let raw = window.raw();
        Box::new(move || wake_window(raw))
    }

    fn set_event_sink(&self, window: WindowId, sink: Rc<dyn WidgetHost>) {
        self.page.inner.set_event_sink(window, sink);
    }

    fn open_window(&self, spec: &PlatformSpec) -> Result<WindowId> {
        self.page.prepare()?;
        let id = self.page.inner.open_window_at(spec, dom::dpi())?;
        let first = self.page.windows.borrow().is_empty();
        let window = PageWindow::open(&self.page, id, spec, first)
            .inspect_err(|_| self.page.inner.close_window(id))?;
        self.page.windows.borrow_mut().insert(id.raw(), window);
        self.page.activate(Some(id.raw()));
        Ok(id)
    }

    fn close_window(&self, window: WindowId) {
        let closed = self.page.windows.borrow_mut().remove(&window.raw());
        if closed.is_none() {
            return;
        }
        self.page
            .timers
            .borrow_mut()
            .retain(|_, timer| timer.window != window);
        self.page.frames.borrow_mut().retain(|w| *w != window);
        self.page.inner.close_window(window);
        let there = |id: &WidgetId| self.page.inner.surface_place(*id).is_some();
        self.page.canvases.borrow_mut().retain(|id, canvas| {
            let stays = there(id);
            if !stays {
                canvas.give_up();
            }
            stays
        });
        self.page.cursors.borrow_mut().retain(|id, _| there(id));
        self.page.forget_lock();
        if self.page.active.get() == Some(window.raw()) {
            self.page.active.set(None);
            // The one on top; the first window lies under them all.
            let windows = self.page.windows.borrow();
            let next = windows.values().max_by_key(|window| window.over.get());
            let next = next.map(|window| window.id.raw());
            drop(windows);
            self.page.activate(next);
        }
    }

    fn set_window_title(&self, window: WindowId, title: &str) {
        if let Some(window) = self.page.window(window.raw()) {
            window.set_title(title);
        }
    }

    fn set_window_enabled(&self, window: WindowId, enabled: bool) {
        if let Some(window) = self.page.window(window.raw()) {
            window.set_enabled(enabled);
        }
    }

    fn capture(&self, window: WindowId) -> Result<Image> {
        // Rendering takes the damage that the page's canvas has not been given.
        let image = self.page.inner.capture(window);
        self.changing(|inner| inner.invalidate_window(window));
        image
    }

    fn create(&self, parent: ParentRef, spec: &NodeSpec) -> Result<WidgetId> {
        self.page.inner.create(parent, spec)
    }

    fn destroy(&self, id: WidgetId) {
        self.page.unlock_pointer(id);
        self.set_native_surface(id, false);
        self.page.cursors.borrow_mut().remove(&id);
        self.changing(|inner| inner.destroy(id));
    }

    fn apply_moves(&self, window: WindowId, moves: &[(WidgetId, Rect)]) {
        self.changing(|inner| inner.apply_moves(window, moves));
        // At once: a message that the node's new size makes finds the canvas at it.
        self.page.place_canvases();
    }

    fn set_visible(&self, id: WidgetId, visible: bool) {
        self.changing(|inner| inner.set_visible(id, visible));
    }

    fn set_enabled(&self, id: WidgetId, enabled: bool) {
        self.changing(|inner| inner.set_enabled(id, enabled));
    }

    fn raise(&self, id: WidgetId) {
        self.changing(|inner| inner.raise(id));
    }

    fn set_cursor(&self, id: WidgetId, cursor: Cursor) {
        self.page.cursors.borrow_mut().insert(id, cursor);
    }

    fn set_clip(&self, id: WidgetId, rect: Option<Rect>) {
        self.changing(|inner| inner.set_clip(id, rect));
    }

    fn set_capture(&self, id: WidgetId) {
        self.page.inner.set_capture(id);
    }

    fn release_capture(&self) {
        self.changing(Backend::release_capture);
    }

    fn set_pointer_lock(&self, id: WidgetId, locked: bool) {
        if locked {
            self.page.lock_pointer(id);
        } else {
            self.page.unlock_pointer(id);
        }
    }

    fn set_native_surface(&self, id: WidgetId, on: bool) {
        if !on {
            if let Some(canvas) = self.page.canvases.borrow_mut().remove(&id) {
                canvas.give_up();
            }
            return;
        }
        if self.page.canvases.borrow().contains_key(&id) {
            return;
        }
        // Without one the node goes on with its painter.
        let Ok(element) = dom::element::<web_sys::HtmlCanvasElement>("canvas", "xui-node") else {
            return;
        };
        // No page makes as many nodes as there are numbers.
        let number = id.raw() as u32;
        let _ = element.set_attribute("data-raw-handle", &number.to_string());
        element.set_hidden(true);
        let canvas = NodeCanvas {
            element,
            handle: Arc::new(PageCanvas::new(number)),
            placed: Cell::new(None),
        };
        self.page.canvases.borrow_mut().insert(id, canvas);
        self.page.place_canvases();
        self.page.ask_for_frame();
    }

    fn native_surface(&self, id: WidgetId) -> Option<NativeSurface> {
        let canvases = self.page.canvases.borrow();
        let canvas = canvases.get(&id)?;
        // It is found by its handle, so it has to be in the page.
        canvas.element.is_connected().then_some(())?;
        Some(canvas.handle.clone())
    }

    fn focus(&self, id: WidgetId) {
        self.changing(|inner| inner.focus(id));
    }

    fn focus_holder(&self, window: WindowId) -> Option<WidgetId> {
        self.page.inner.focus_holder(window)
    }

    fn set_text(&self, id: WidgetId, text: &str) {
        self.changing(|inner| inner.set_text(id, text));
    }

    fn text(&self, id: WidgetId) -> String {
        self.page.inner.text(id)
    }

    /// What was pasted last with the keyboard, or copied here: a page may not look
    /// at the clipboard by itself, so a Paste command of a menu brings that.
    fn clipboard_text(&self) -> Option<String> {
        self.page.clipboard.borrow().clone()
    }

    fn set_clipboard_text(&self, text: &str) {
        self.page.copy(text);
    }

    fn bounds(&self, id: WidgetId) -> Rect {
        self.page.inner.bounds(id)
    }

    fn parent(&self, id: WidgetId) -> Option<WidgetId> {
        self.page.inner.parent(id)
    }

    fn invalidate(&self, id: WidgetId) {
        self.changing(|inner| inner.invalidate(id));
    }

    fn invalidate_rect(&self, id: WidgetId, rect: Rect) {
        self.changing(|inner| inner.invalidate_rect(id, rect));
    }

    fn set_painter(&self, id: WidgetId, painter: Painter) {
        self.changing(|inner| inner.set_painter(id, painter));
    }

    fn measure_text(&self, text: &str, style: &TextStyle, dpi: u32) -> TextMetrics {
        self.page.inner.measure_text(text, style, dpi)
    }

    fn text_shaper(&self) -> Box<dyn TextShaper> {
        self.page.inner.text_shaper()
    }

    fn layout_text(
        &self,
        text: &str,
        spec: &FontSpec,
        max_width: f32,
        dpi: u32,
    ) -> Box<dyn TextLayout> {
        self.page.inner.layout_text(text, spec, max_width, dpi)
    }

    fn dpi(&self, window: WindowId) -> u32 {
        self.page.inner.dpi(window)
    }

    fn client_rect(&self, window: WindowId) -> Rect {
        self.page.inner.client_rect(window)
    }

    fn system_theme(&self) -> Option<Theme> {
        Some(dom::theme())
    }

    fn prefers_reduced_motion(&self) -> bool {
        dom::media("(prefers-reduced-motion: reduce)")
    }

    fn now(&self) -> Option<Duration> {
        let clock = web_sys::window()?.performance()?;
        Duration::try_from_secs_f64(clock.now() / 1000.0).ok()
    }

    fn request_frame(&self, window: WindowId) -> bool {
        let mut frames = self.page.frames.borrow_mut();
        if !frames.contains(&window) {
            frames.push(window);
        }
        self.page.ask_for_frame();
        true
    }

    fn set_theme(&self, window: WindowId, theme: &Theme) {
        dom::paint_frames(theme);
        self.changing(|inner| inner.set_theme(window, theme));
    }

    fn set_timer(&self, window: WindowId, millis: u32) -> TimerId {
        // Nothing would stop one of a window that is closed.
        if self.page.window(window.raw()).is_none() {
            return TimerId(0);
        }
        let id = self.page.next_timer.get();
        let page = Rc::downgrade(&self.page);
        let fire = Closure::<dyn Fn()>::new(move || {
            if let Some(page) = page.upgrade() {
                page.inject(window, Event::Timer { id: TimerId(id) });
            }
        });
        let call = fire.as_ref().unchecked_ref();
        let millis = i32::try_from(millis).unwrap_or(i32::MAX);
        let started = web_sys::window().and_then(|window| {
            window
                .set_interval_with_callback_and_timeout_and_arguments_0(call, millis)
                .ok()
        });
        let Some(started) = started else {
            return TimerId(0);
        };
        self.page.next_timer.set(id + 1);
        let timer = Interval {
            window,
            id: started,
            _fire: fire,
        };
        self.page.timers.borrow_mut().insert(id, timer);
        TimerId(id)
    }

    fn kill_timer(&self, _window: WindowId, id: TimerId) {
        // Taken out first: dropping it calls the browser.
        let stopped = self.page.timers.borrow_mut().remove(&id.0);
        drop(stopped);
    }
}
