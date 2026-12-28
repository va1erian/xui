#![forbid(unsafe_code)]

//! An offscreen [`xui_core::backend::Backend`] that composites the portable
//! widgets into a software [`Surface`] instead of a window.
//!
//! It runs on every platform with no UI toolkit, so the same widget code that
//! the windowed backends host can be rendered and snapshot-tested here (including
//! on headless CI runners). The windowing shell builds on the same surface.

use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use xui_core::Theme;
use xui_core::backend::{
    Event, PlatformSpec, Result as BackendResult, WidgetId, WindowIcon, WindowId,
};
use xui_core::router::WidgetHost;

use crate::Surface;
use crate::text_layout::CosmicShaper;
#[cfg(all(feature = "web-backend", target_arch = "wasm32", target_os = "unknown"))]
use xui_core::Rect;

mod backend;
#[cfg(test)]
mod capture_tests;
mod geometry;
mod gl_fallback;
mod input;
mod present;
#[cfg(test)]
mod tests;
mod time;

use gl_fallback::GlContent;
pub use present::PresentedFrame;

use crate::scene::{Node, Scene};

/// The default dots-per-inch a surface is rendered at.
const DEFAULT_DPI: u32 = 96;

struct OffscreenWindow {
    /// The window's persistent frame; `None` only while a frame is being
    /// painted (see [`OffscreenBackend::present`]).
    surface: Option<Surface>,
    sink: Option<Rc<dyn WidgetHost>>,
    theme: Theme,
    dpi: u32,
    width: i32,
    height: i32,
    /// Window- and node-level GL content, painted through its software fallback
    /// (the offscreen backend never has a GL context). A no-op when the
    /// `winit-backend` feature is off.
    gl: GlContent,
    /// The node with the keyboard focus, which receives injected key and character
    /// events as it would from a real backend. Each window keeps its own while
    /// another is active.
    focused: Option<WidgetId>,
    /// The node the pointer is over, so a move to another tells it it left.
    hover: Option<WidgetId>,
    /// Whether the pointer left the window and has not moved in it since.
    pointer_outside: bool,
    /// The last icon the app set with `Backend::set_window_icon`.
    icon: Option<WindowIcon>,
}

/// A backend that renders into a software surface.
///
/// It reports no reduced-motion preference by default, whatever the machine's
/// setting, so a headless render is the same everywhere. A test that exercises
/// the reduced-motion path sets it with
/// [`OffscreenBackend::set_prefers_reduced_motion`].
pub struct OffscreenBackend {
    windows: RefCell<HashMap<u64, OffscreenWindow>>,
    nodes: RefCell<Scene>,
    next_window: std::cell::Cell<u64>,
    next_widget: std::cell::Cell<u64>,
    /// The node the pointer is captured by, if any.
    captured: RefCell<Option<WidgetId>>,
    /// The node that locked the pointer, if any; recorded for tests, since
    /// there is no cursor to hide.
    pointer_lock: RefCell<Option<WidgetId>>,
    /// The windows currently being composited, so a painter that captures its
    /// own window (re-entering `render`) is refused instead of recursing.
    rendering: RefCell<HashSet<u64>>,
    text: OnceCell<CosmicShaper>,
    /// The dots-per-inch `Backend::open_window` renders new windows at.
    dpi: u32,
    /// Work to do when the loop "runs": a scripted session for a headless
    /// render, taken and executed once by `Backend::run`.
    run_hook: RefCell<Option<Box<dyn FnOnce()>>>,
    /// What `Backend::prefers_reduced_motion` answers; `false` unless a test
    /// scripts it with [`OffscreenBackend::set_prefers_reduced_motion`].
    prefers_reduced_motion: std::cell::Cell<bool>,
    /// What `Backend::now` answers; `None` (no clock) unless a test scripts it.
    now: std::cell::Cell<Option<std::time::Duration>>,
    /// How many frames `Backend::request_frame` was asked for.
    frame_requests: std::cell::Cell<u32>,
}

impl Default for OffscreenBackend {
    fn default() -> OffscreenBackend {
        OffscreenBackend::new()
    }
}

impl OffscreenBackend {
    /// The node that currently holds the pointer lock, if any.
    pub fn pointer_lock(&self) -> Option<WidgetId> {
        *self.pointer_lock.borrow()
    }

    /// A backend with no windows.
    pub fn new() -> OffscreenBackend {
        OffscreenBackend {
            windows: RefCell::new(HashMap::new()),
            nodes: RefCell::new(Scene::new()),
            next_window: std::cell::Cell::new(1),
            next_widget: std::cell::Cell::new(1),
            captured: RefCell::new(None),
            pointer_lock: RefCell::new(None),
            rendering: RefCell::new(HashSet::new()),
            text: OnceCell::new(),
            dpi: DEFAULT_DPI,
            run_hook: RefCell::new(None),
            prefers_reduced_motion: std::cell::Cell::new(false),
            now: std::cell::Cell::new(None),
            frame_requests: std::cell::Cell::new(0),
        }
    }

    /// A backend whose windows are rendered at `dpi` (the layout is in design
    /// units, so a higher value gives a proportionally larger image).
    pub fn with_dpi(dpi: u32) -> OffscreenBackend {
        OffscreenBackend {
            dpi,
            ..OffscreenBackend::new()
        }
    }

    /// Sets the work `Backend::run` performs. The offscreen loop has nothing
    /// to wait for, so `run` executes this once, after the app is built and
    /// while its window is still open, then returns.
    pub fn set_run_hook(&self, hook: impl FnOnce() + 'static) {
        *self.run_hook.borrow_mut() = Some(Box::new(hook));
    }

    /// Scripts the answer to
    /// [`Backend::prefers_reduced_motion`](xui_core::backend::Backend::prefers_reduced_motion),
    /// so a headless test or render can exercise an app's reduced-motion path.
    /// It is `false` until set: the offscreen backend never reads the
    /// machine's setting, which keeps a headless render deterministic.
    pub fn set_prefers_reduced_motion(&self, reduced: bool) {
        self.prefers_reduced_motion.set(reduced);
    }

    /// The last icon set on `window` with
    /// [`Backend::set_window_icon`](xui_core::backend::Backend::set_window_icon),
    /// so an app's tests can check that it set one.
    pub fn window_icon(&self, window: WindowId) -> Option<WindowIcon> {
        self.windows
            .borrow()
            .get(&window.raw())
            .and_then(|entry| entry.icon.clone())
    }

    /// How many windows are open.
    pub fn window_count(&self) -> usize {
        self.windows.borrow().len()
    }

    /// Delivers a wake to `window`'s sink, so queued messages reach the app's
    /// `update` as they would when a window system wakes the loop.
    pub fn pump(&self, window: WindowId) {
        let sink = self
            .windows
            .borrow()
            .get(&window.raw())
            .and_then(|entry| entry.sink.clone());
        if let Some(sink) = sink {
            sink.deliver(WidgetId::NONE, &Event::Wake);
        }
    }

    fn allocate(cell: &std::cell::Cell<u64>) -> u64 {
        let id = cell.get();
        cell.set(id + 1);
        id
    }

    /// Opens a window rendered at `dpi`, so a test can exercise high-DPI
    /// layouts. [`xui_core::backend::Backend::open_window`] uses
    /// the backend's own DPI.
    pub fn open_window_at(&self, spec: &PlatformSpec, dpi: u32) -> BackendResult<WindowId> {
        let id = WindowId::from_raw(Self::allocate(&self.next_window));
        let width = spec.width.to_px(dpi).value().max(1) as u32;
        let height = spec.height.to_px(dpi).value().max(1) as u32;
        self.windows.borrow_mut().insert(
            id.raw(),
            OffscreenWindow {
                surface: Some(Surface::new(width, height)),
                sink: None,
                theme: Theme::light(),
                dpi,
                width: width as i32,
                height: height as i32,
                gl: GlContent::new(),
                focused: None,
                hover: None,
                pointer_outside: false,
                icon: None,
            },
        );
        Ok(id)
    }

    /// Installs `widget` as `window`'s GL content. The offscreen backend has no
    /// GPU, so [`OffscreenBackend::render`] paints the widget's software
    /// fallback; this mirrors the windowed backend's seam and lets a headless
    /// test exercise the fallback.
    ///
    /// The `winit-backend` feature (with it the [`GlWidget`] seam) is required.
    #[cfg(feature = "winit-backend")]
    pub fn set_gl_content<W: crate::gl::GlWidget + 'static>(&self, window: WindowId, widget: W) {
        if let Some(entry) = self.windows.borrow_mut().get_mut(&window.raw()) {
            entry.gl.set_window(widget);
        }
        self.invalidate_window(window);
    }

    /// Removes `window`'s GL content.
    #[cfg(feature = "winit-backend")]
    pub fn clear_gl_content(&self, window: WindowId) {
        if let Some(entry) = self.windows.borrow_mut().get_mut(&window.raw()) {
            entry.gl.clear_window();
        }
        self.invalidate_window(window);
    }

    /// Installs `widget` as the GL content of the node `id`, painted through its
    /// software fallback at the node's bounds. Mirrors the windowed backend's
    /// per-node seam and lets a headless test exercise the fallback in a pane.
    ///
    /// The `winit-backend` feature (with it the [`GlWidget`] seam) is required.
    #[cfg(feature = "winit-backend")]
    pub fn set_gl_content_on<W: crate::gl::GlWidget + 'static>(&self, id: WidgetId, widget: W) {
        let window = self.nodes.borrow().window_of(id);
        if let Some(window) = window
            && let Some(entry) = self.windows.borrow_mut().get_mut(&window.raw())
        {
            entry.gl.set_node(id, widget);
            self.invalidate_window(window);
        }
    }

    /// Removes the GL content of the node `id`.
    #[cfg(feature = "winit-backend")]
    pub fn clear_gl_content_on(&self, id: WidgetId) {
        let window = self.nodes.borrow().window_of(id);
        if let Some(window) = window
            && let Some(entry) = self.windows.borrow_mut().get_mut(&window.raw())
        {
            entry.gl.clear_node(id);
            self.invalidate_window(window);
        }
    }

    /// The node of `window` that has the keyboard focus there.
    pub(super) fn focused_in(&self, window: WindowId) -> Option<WidgetId> {
        let windows = self.windows.borrow();
        windows.get(&window.raw()).and_then(|entry| entry.focused)
    }

    /// Gives the focus of `window` to `id`, and returns the node that had it.
    pub(super) fn replace_focus(&self, window: WindowId, id: Option<WidgetId>) -> Option<WidgetId> {
        let mut windows = self.windows.borrow_mut();
        let entry = windows.get_mut(&window.raw())?;
        std::mem::replace(&mut entry.focused, id)
    }

    /// Forgets the focus where its node is gone.
    pub(super) fn forget_focus_if_gone(&self) {
        let nodes = self.nodes.borrow();
        for window in self.windows.borrow_mut().values_mut() {
            window.focused = window.focused.filter(|id| nodes.contains(*id));
        }
    }

    /// The dots-per-inch `window` is rendered at.
    pub fn dpi_of(&self, window: WindowId) -> u32 {
        self.windows
            .borrow()
            .get(&window.raw())
            .map_or(DEFAULT_DPI, |entry| entry.dpi)
    }

    /// Gives `window` another size and resolution, in device pixels. Its next
    /// frame is painted whole.
    #[cfg(any(
        test,
        all(feature = "web-backend", target_arch = "wasm32", target_os = "unknown")
    ))]
    pub(crate) fn resize(&self, window: WindowId, (width, height): (u32, u32), dpi: u32) {
        if let Some(entry) = self.windows.borrow_mut().get_mut(&window.raw()) {
            // While a frame is painted the surface is lent out; the page only
            // reports sizes between events, so there is always one to replace.
            entry.surface = Some(Surface::new(width, height));
            entry.width = i32::try_from(width).unwrap_or(i32::MAX);
            entry.height = i32::try_from(height).unwrap_or(i32::MAX);
            entry.dpi = dpi;
        }
        self.invalidate_window(window);
    }

    /// The node whose pointer shape is shown at `(x, y)` of `window`: the one
    /// that captured the pointer, or the topmost there.
    #[cfg(any(
        test,
        all(feature = "web-backend", target_arch = "wasm32", target_os = "unknown")
    ))]
    pub(crate) fn pointed(&self, window: WindowId, x: i32, y: i32) -> Option<WidgetId> {
        let captured = *self.captured.borrow();
        let under = || crate::geometry::hit_test(&self.nodes.borrow(), window, x, y);
        captured.or_else(|| under().map(|(id, _, _)| id))
    }

    /// Tells `window`'s host that the system now prefers `theme`.
    #[cfg(all(feature = "web-backend", target_arch = "wasm32", target_os = "unknown"))]
    pub(crate) fn system_theme_changed(&self, window: WindowId, theme: Theme) {
        // Out of the borrow: the host applies the theme through the backend.
        let sink = self
            .windows
            .borrow()
            .get(&window.raw())
            .and_then(|entry| entry.sink.clone());
        if let Some(sink) = sink {
            sink.system_theme_changed(theme);
        }
    }

    /// The window and the place of the native surface of `id`, and whether it
    /// is shown; see [`crate::geometry::surface_place`].
    #[cfg(all(feature = "web-backend", target_arch = "wasm32", target_os = "unknown"))]
    pub(crate) fn surface_place(&self, id: WidgetId) -> Option<(WindowId, Rect, bool)> {
        crate::geometry::surface_place(&self.nodes.borrow(), id)
    }

    fn with_node<R>(&self, id: WidgetId, f: impl FnOnce(&mut Node) -> R) -> Option<R> {
        self.nodes.borrow_mut().get_mut(id).map(f)
    }
}
