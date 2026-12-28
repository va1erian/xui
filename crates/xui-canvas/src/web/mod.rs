#![forbid(unsafe_code)]

//! [`WebBackend`]: xui in a web page.
//!
//! The widgets are painted by the [`OffscreenBackend`], which also finds the node
//! an event is for; this module gives it the page. The first window fills the
//! page and any further one floats over it with a caption of its own
//! ([`window`]). A hidden text field takes the keyboard ([`keyboard`]), and
//! [`contract`] implements the [`Backend`](xui_core::backend::Backend) over both.
//!
//! The browser owns the event loop, so `run` returns at once and the app lives on
//! in [`Page::app`]: every event, timer, wake and frame is a call from the
//! browser. A frame is asked for only when something changed, so an idle app costs
//! nothing.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::{Rc, Weak};
use std::sync::Arc;

use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;
use xui_core::backend::{BackendError, Cursor, Event, WidgetId, WindowId};
use xui_core::geometry::Rect;

use crate::OffscreenBackend;
use crate::sys::page_canvas::PageCanvas;

mod contract;
mod dom;
mod frame;
mod keyboard;
mod lock;
mod lock_state;
mod pointer;
pub(crate) mod translate;
mod window;

use dom::Listener;
use window::PageWindow;

/// The resolution of a page that is not zoomed on an ordinary display.
const USUAL_DPI: f64 = 96.0;

/// A backend whose windows are elements of the web page it runs in.
///
/// Register the fonts first ([`add_font`](crate::add_font)): a page cannot read
/// those of the system.
pub struct WebBackend {
    page: Rc<Page>,
}

impl WebBackend {
    /// The backend of this page.
    pub fn new() -> WebBackend {
        WebBackend { page: Page::new() }
    }
}

impl Default for WebBackend {
    fn default() -> WebBackend {
        WebBackend::new()
    }
}

/// A canvas of its own that a node was given.
struct NodeCanvas {
    element: web_sys::HtmlCanvasElement,
    handle: Arc<PageCanvas>,
    /// Where it was last put, whether it was shown, and the window's `shifts`.
    placed: Cell<Option<(Rect, bool, u32)>>,
}

/// A repeating timer of the browser. Dropping it stops it.
struct Interval {
    window: WindowId,
    id: i32,
    _fire: Closure<dyn Fn()>,
}

impl Drop for Interval {
    fn drop(&mut self) {
        if let Some(window) = web_sys::window() {
            window.clear_interval_with_handle(self.id);
        }
    }
}

impl NodeCanvas {
    /// Takes it out of the page; whoever keeps its handle is refused from now on.
    fn give_up(&self) {
        self.handle.orphan();
        self.element.remove();
    }
}

/// What the browser calls back for frames and for wakes, made once.
struct Calls {
    frame: Closure<dyn Fn()>,
    _wake: Listener,
    waker: web_sys::MessagePort,
    /// Takes the refusals of the clipboard, which would be reported as errors.
    refused: Closure<dyn FnMut(wasm_bindgen::JsValue)>,
    _theme: Option<Listener>,
    style: web_sys::Element,
}

impl Drop for Calls {
    fn drop(&mut self) {
        self.style.remove();
    }
}

/// The state of the page.
struct Page {
    inner: OffscreenBackend,
    windows: RefCell<BTreeMap<u64, Rc<PageWindow>>>,
    /// The window that has the keyboard.
    active: Cell<Option<u64>>,
    keyboard: RefCell<Option<keyboard::Keyboard>>,
    cursors: RefCell<HashMap<WidgetId, Cursor>>,
    canvases: RefCell<BTreeMap<WidgetId, NodeCanvas>>,
    timers: RefCell<HashMap<usize, Interval>>,
    next_timer: Cell<usize>,
    /// The windows that asked for an [`Event::Frame`].
    frames: RefCell<Vec<WindowId>>,
    /// The windows to wake.
    woken: RefCell<Vec<u64>>,
    /// What tells that the display's scale is no longer what it was.
    scale: RefCell<Option<Listener>>,
    /// The scale that the windows were measured at.
    measured_at: Cell<f64>,
    /// The frame that was asked of the browser and has not come.
    expected: Cell<Option<i32>>,
    calls: RefCell<Option<Calls>>,
    clipboard: RefCell<Option<String>>,
    lock: lock_state::Lock,
    /// The place of the topmost floating window in their pile.
    top: Cell<u32>,
    /// The running app, from [`Backend::keep_running`](xui_core::backend::Backend::keep_running).
    app: RefCell<Option<Rc<dyn Any>>>,
}

thread_local! {
    /// The page that a waker wakes, which may hold nothing of the page itself:
    /// a waker has to be `Send`.
    static PAGE: RefCell<Weak<Page>> = const { RefCell::new(Weak::new()) };
}

impl Page {
    fn new() -> Rc<Page> {
        let page = Rc::new(Page {
            inner: OffscreenBackend::new(),
            windows: RefCell::default(),
            active: Cell::new(None),
            keyboard: RefCell::default(),
            cursors: RefCell::default(),
            canvases: RefCell::default(),
            timers: RefCell::default(),
            next_timer: Cell::new(1),
            frames: RefCell::default(),
            woken: RefCell::default(),
            scale: RefCell::default(),
            measured_at: Cell::new(1.0),
            expected: Cell::new(None),
            calls: RefCell::default(),
            clipboard: RefCell::default(),
            lock: lock_state::Lock::default(),
            top: Cell::new(0),
            app: RefCell::default(),
        });
        PAGE.set(Rc::downgrade(&page));
        page
    }

    /// Makes what is needed once per page, with the first window.
    fn prepare(self: &Rc<Page>) -> Result<(), BackendError> {
        if self.calls.borrow().is_some() {
            return Ok(());
        }
        let page = Rc::downgrade(self);
        let frame = Closure::<dyn Fn()>::new(move || {
            if let Some(page) = page.upgrade() {
                page.expected.set(None);
                page.frame();
            }
        });
        // A message to oneself is the only way to be called again soon that is
        // neither held back, as timers are, nor run before the browser may paint.
        let channel = web_sys::MessageChannel::new().map_err(dom::failed("a wake"))?;
        let page = Rc::downgrade(self);
        let port = channel.port1();
        let wake = Listener::new(&port, "message", move |_: web_sys::Event| {
            if let Some(page) = page.upgrade() {
                page.wake();
            }
        });
        port.start();
        *self.calls.borrow_mut() = Some(Calls {
            frame,
            _wake: wake,
            waker: channel.port2(),
            refused: Closure::new(|_| ()),
            _theme: self.follow_theme(),
            style: dom::add_style()?,
        });
        *self.keyboard.borrow_mut() = Some(keyboard::Keyboard::new(self)?);
        self.follow_scale();
        Ok(())
    }

    /// Takes what [`Page::prepare`] made out of the page again, once the app has quit.
    fn leave(&self) {
        if self.windows.borrow().is_empty() {
            let (keyboard, calls) = (self.keyboard.take(), self.calls.take());
            self.scale.take();
            // It would call what is about to be gone.
            if let (Some(frame), Some(window)) = (self.expected.take(), web_sys::window()) {
                let _ = window.cancel_animation_frame(frame);
            }
            drop((keyboard, calls));
        }
    }

    /// Has the browser tell when the page is zoomed or comes to a display of another
    /// scale, which need not change the size of anything on the page.
    fn follow_scale(self: &Rc<Page>) {
        let page = Rc::downgrade(self);
        let changed = move |_: web_sys::Event| {
            if let Some(page) = page.upgrade() {
                page.frame();
                // The query is about one scale only.
                page.follow_scale();
            }
        };
        self.measured_at.set(dom::raw_scale());
        let query = format!("(resolution: {}dppx)", dom::raw_scale());
        let list = web_sys::window().and_then(|window| window.match_media(&query).ok().flatten());
        let listener = list.map(|list| Listener::new(&list, "change", changed));
        *self.scale.borrow_mut() = listener;
    }

    /// Has the browser tell when the system turns dark or light.
    fn follow_theme(self: &Rc<Page>) -> Option<Listener> {
        let list = web_sys::window()?.match_media("(prefers-color-scheme: dark)");
        let page = Rc::downgrade(self);
        let changed = move |_: web_sys::Event| {
            let Some(page) = page.upgrade() else {
                return;
            };
            let windows: Vec<u64> = page.windows.borrow().keys().copied().collect();
            for raw in windows {
                let window = WindowId::from_raw(raw);
                page.inner.system_theme_changed(window, dom::theme());
            }
            page.ask_for_frame();
        };
        let list = list.ok()??;
        Some(Listener::new(&list, "change", changed))
    }

    /// Measures all windows again if the scale is no longer that of the last time.
    fn check_scale(&self) {
        let scale = dom::raw_scale();
        if self.measured_at.replace(scale) == scale {
            return;
        }
        let windows: Vec<_> = self.windows.borrow().values().cloned().collect();
        for window in windows {
            window.measure(self, None);
        }
    }

    /// Delivers `event` as the offscreen backend routes it, and has what it
    /// changed painted.
    fn inject(&self, window: WindowId, event: Event) -> bool {
        let handled = self.inner.inject(window, event);
        self.ask_for_frame();
        handled
    }

    /// Asks the browser to call [`Page::frame`] before it paints next.
    fn ask_for_frame(&self) {
        if self.expected.get().is_some() {
            return;
        }
        let calls = self.calls.borrow();
        let (Some(calls), Some(window)) = (calls.as_ref(), web_sys::window()) else {
            return;
        };
        let call = calls.frame.as_ref().unchecked_ref();
        self.expected.set(window.request_animation_frame(call).ok());
    }

    /// Runs animations and paints what changed.
    fn frame(&self) {
        // Chromium does not tell of every change.
        self.check_scale();
        let due = std::mem::take(&mut *self.frames.borrow_mut());
        for window in due {
            self.inject(window, Event::Frame);
        }
        self.present();
    }

    /// Paints what changed in every window, and puts the canvases of nodes where
    /// their nodes are now.
    fn present(&self) {
        let windows: Vec<_> = self.windows.borrow().values().cloned().collect();
        self.place_canvases();
        for window in windows {
            window.present(&self.inner);
        }
    }

    /// Has `window` woken soon.
    fn wake_soon(&self, window: u64) {
        let mut woken = self.woken.borrow_mut();
        let first = woken.is_empty();
        if !woken.contains(&window) {
            woken.push(window);
        }
        if first && let Some(calls) = &*self.calls.borrow() {
            let _ = calls.waker.post_message(&wasm_bindgen::JsValue::NULL);
        }
    }

    fn wake(&self) {
        let woken = std::mem::take(&mut *self.woken.borrow_mut());
        for window in woken {
            self.inject(WindowId::from_raw(window), Event::Wake);
        }
    }

    /// Moves the canvases of nodes to their nodes. One that comes, goes or is emptied
    /// leaves the node's own painting to be seen, which is then made anew.
    fn place_canvases(&self) {
        let mut stale = Vec::new();
        for (&id, canvas) in &*self.canvases.borrow() {
            let Some((window, rect, shown)) = self.inner.surface_place(id) else {
                continue;
            };
            // One of a window that is being opened comes with the next frame.
            let Some(window) = self.window(window.raw()) else {
                continue;
            };
            let place = Some((rect, shown, window.shifts.get()));
            let before = canvas.placed.replace(place);
            if before == place {
                continue;
            }
            let emptied = window.place(&canvas.element, rect, shown);
            if emptied || before.map(|(_, shown, _)| shown) != Some(shown) {
                stale.push(id);
            }
        }
        for id in stale {
            xui_core::backend::Backend::invalidate(&self.inner, id);
        }
    }

    fn window(&self, raw: u64) -> Option<Rc<PageWindow>> {
        self.windows.borrow().get(&raw).cloned()
    }

    /// Gives the keyboard to the window `raw`, telling it and the one that had it.
    fn activate(&self, raw: Option<u64>) {
        let before = self.active.replace(raw);
        if before != raw {
            if let Some(before) = before {
                self.tell_active(before, false);
            }
            if let Some(raw) = raw {
                self.tell_active(raw, true);
            }
        }
        if raw.is_some()
            && let Some(keyboard) = &*self.keyboard.borrow()
        {
            keyboard.focus();
        }
    }

    fn tell_active(&self, raw: u64, active: bool) {
        let minimized = false;
        self.inject(
            WindowId::from_raw(raw),
            Event::Activate { active, minimized },
        );
    }
}

/// Wakes the window `raw` of the page of this thread; other threads have none.
fn wake_window(raw: u64) {
    if let Some(page) = PAGE.with_borrow(Weak::upgrade) {
        page.wake_soon(raw);
    }
}
