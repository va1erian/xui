#![forbid(unsafe_code)]

//! A test-only backend that creates no windows: it records what the front layer
//! asks for and lets a test inject events. It proves the [`Backend`] contract
//! is implementable without a platform and gives the widget layer a way to be
//! tested headlessly.
//!
//! [`Backend`]: super::Backend

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use super::dialog::{FileDialogOutcome, FileDialogRequest};
use super::event::{Event, TimerId};
use super::ids::{WidgetId, WindowId};
use super::node::{NodeKind, ParentRef};
use super::{Painter, PlatformSpec, WindowIcon};
use crate::geometry::Rect;
use crate::router::WidgetHost;
use crate::theme::Theme;

mod backend;
mod canvas;
mod frames;
#[cfg(test)]
mod tests;
mod text;

pub(crate) use canvas::DrawOp;
pub(crate) use canvas::RecordingCanvas;
/// A node the headless backend recorded.
#[derive(Clone)]
struct Node {
    kind: NodeKind,
    parent: ParentRef,
    bounds: Rect,
    text: String,
    visible: bool,
    enabled: bool,
    painter: Option<Painter>,
    ops: Vec<DrawOp>,
    /// The clip set with [`Backend::set_clip`], recorded for tests.
    ///
    /// [`Backend::set_clip`]: super::Backend::set_clip
    clip: Option<Rect>,
    /// Whether the node asked to be a transient popup surface.
    popup: bool,
    /// Whether it was given a window of its own.
    detached: bool,
}

/// A window the headless backend recorded.
struct SinkWindow {
    title: String,
    /// The last icon set with [`Backend::set_window_icon`](super::Backend::set_window_icon).
    icon: Option<WindowIcon>,
    client: Rect,
    dpi: u32,
    sink: Option<Rc<dyn WidgetHost>>,
    theme: Theme,
    wakes: u32,
    /// Wakes requested and not yet delivered by [`HeadlessBackend::pump_wakes`].
    pending_wakes: u32,
    /// Whether the window is enabled. A modal opener is disabled while its
    /// child runs.
    enabled: bool,
    /// The window it was opened as a modal one of.
    owner: Option<WindowId>,
}

/// One change to a window, in the order they were made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum WindowCall {
    Enabled(WindowId, bool),
    Themed(WindowId),
    Closed(WindowId),
}

/// What the headless backend recorded so far.
pub struct HeadlessBackend {
    state: RefCell<State>,
}

struct State {
    next_window: u64,
    next_widget: u64,
    next_timer: u64,
    quit: bool,
    focused: Option<WidgetId>,
    captured: Option<WidgetId>,
    pointer_lock: Option<WidgetId>,
    moves: u32,
    /// The window changes made, for tests of their order.
    window_calls: Vec<WindowCall>,
    /// Run by `run_modal`: what happens while the modal loop runs.
    modal_hook: Option<Rc<dyn Fn(WindowId)>>,
    /// Run inside every `apply_moves`, after the moves are recorded.
    move_hook: Option<std::rc::Rc<dyn Fn()>>,
    invalidations: u32,
    windows: HashMap<u64, SinkWindow>,
    nodes: HashMap<u64, Node>,
    /// The answer the next [`Backend::file_dialog`] gives. `Declined` by
    /// default; a test scripts `Chosen`/`Cancelled` to skip the portable modal.
    ///
    /// [`Backend::file_dialog`]: super::Backend::file_dialog
    file_dialog: FileDialogOutcome,
    /// The last request handed to [`Backend::file_dialog`], for tests.
    ///
    /// [`Backend::file_dialog`]: super::Backend::file_dialog
    file_dialog_request: Option<FileDialogRequest>,
    /// The answer [`Backend::prefers_reduced_motion`] gives. `false` by
    /// default, like a backend that cannot read the setting.
    ///
    /// [`Backend::prefers_reduced_motion`]: super::Backend::prefers_reduced_motion
    prefers_reduced_motion: bool,
    /// The answer [`Backend::now`] gives: `None` until a test scripts a time.
    ///
    /// [`Backend::now`]: super::Backend::now
    now: Option<Duration>,
    /// Whether [`Backend::request_frame`] is honoured (the default) or
    /// refused, like a backend with no frame pacing.
    ///
    /// [`Backend::request_frame`]: super::Backend::request_frame
    frame_pacing: bool,
    /// How many frames were asked for.
    frame_requests: u32,
    /// The timers started and not yet killed.
    timers: Vec<TimerId>,
    /// Whether [`Backend::set_timer`] can start one.
    ///
    /// [`Backend::set_timer`]: super::Backend::set_timer
    timers_available: bool,
    /// Whether [`Backend::set_detached`] gives a node a window (not by
    /// default, like a backend without such windows).
    ///
    /// [`Backend::set_detached`]: super::Backend::set_detached
    detaches: bool,
}

impl HeadlessBackend {
    /// Runs `hook` inside every later `apply_moves`: a stand-in for a
    /// backend that runs a layout pass before the call returns.
    pub(crate) fn on_moves(&self, hook: impl Fn() + 'static) {
        self.state.borrow_mut().move_hook = Some(std::rc::Rc::new(hook));
    }

    /// Runs `hook` inside every later `run_modal`, given the modal window: a
    /// stand-in for what the user does while the loop runs.
    pub(crate) fn on_modal(&self, hook: impl Fn(WindowId) + 'static) {
        self.state.borrow_mut().modal_hook = Some(Rc::new(hook));
    }

    /// Lets [`Backend::set_detached`] give nodes windows of their own.
    ///
    /// [`Backend::set_detached`]: super::Backend::set_detached
    pub(crate) fn allow_detaching(&self) {
        self.state.borrow_mut().detaches = true;
    }

    /// The window changes made so far.
    pub(crate) fn window_calls(&self) -> Vec<WindowCall> {
        self.state.borrow().window_calls.clone()
    }

    /// The window `window` was opened as a modal one of.
    pub(crate) fn window_owner(&self, window: WindowId) -> Option<WindowId> {
        self.state.borrow().windows.get(&window.raw())?.owner
    }

    /// Tells `window`'s sink that the system's theme is now `theme`.
    pub(crate) fn change_system_theme(&self, window: WindowId, theme: Theme) {
        let sink = self
            .state
            .borrow()
            .windows
            .get(&window.raw())
            .and_then(|w| w.sink.clone());
        if let Some(sink) = sink {
            sink.system_theme_changed(theme);
        }
    }

    /// An empty backend.
    pub fn new() -> HeadlessBackend {
        HeadlessBackend {
            state: RefCell::new(State {
                next_window: 1,
                next_widget: 1,
                next_timer: 1,
                quit: false,
                focused: None,
                captured: None,
                pointer_lock: None,
                moves: 0,
                window_calls: Vec::new(),
                modal_hook: None,
                move_hook: None,
                invalidations: 0,
                windows: HashMap::new(),
                nodes: HashMap::new(),
                file_dialog: FileDialogOutcome::Declined,
                file_dialog_request: None,
                prefers_reduced_motion: false,
                now: None,
                frame_pacing: true,
                frame_requests: 0,
                timers: Vec::new(),
                timers_available: true,
                detaches: false,
            }),
        }
    }

    /// Scripts the answer [`Backend::prefers_reduced_motion`] gives.
    ///
    /// [`Backend::prefers_reduced_motion`]: super::Backend::prefers_reduced_motion
    pub fn set_prefers_reduced_motion(&self, reduced: bool) {
        self.state.borrow_mut().prefers_reduced_motion = reduced;
    }

    /// Scripts the outcome the next [`Backend::file_dialog`] returns.
    ///
    /// [`Backend::file_dialog`]: super::Backend::file_dialog
    pub fn set_file_dialog(&self, outcome: FileDialogOutcome) {
        self.state.borrow_mut().file_dialog = outcome;
    }

    /// The last request the front layer handed [`Backend::file_dialog`].
    ///
    /// [`Backend::file_dialog`]: super::Backend::file_dialog
    pub fn file_dialog_request(&self) -> Option<FileDialogRequest> {
        self.state.borrow().file_dialog_request.clone()
    }

    /// Whether the loop was asked to quit.
    pub fn quit_requested(&self) -> bool {
        self.state.borrow().quit
    }

    /// The node a widget id names, if any.
    pub fn node(&self, id: WidgetId) -> Option<(NodeKind, Rect, String, bool, bool)> {
        self.state.borrow().nodes.get(&id.raw()).map(|node| {
            (
                node.kind,
                node.bounds,
                node.text.clone(),
                node.visible,
                node.enabled,
            )
        })
    }

    /// The drawing commands `id` recorded during the last [`render`].
    ///
    /// [`render`]: HeadlessBackend::render
    pub fn ops(&self, id: WidgetId) -> Vec<DrawOp> {
        self.state
            .borrow()
            .nodes
            .get(&id.raw())
            .map(|node| node.ops.clone())
            .unwrap_or_default()
    }

    /// Runs `id`'s registered painter as a backend would on paint, recording
    /// the drawing commands it makes.
    pub fn render(&self, id: WidgetId) {
        let (bounds, painter) = match self.state.borrow().nodes.get(&id.raw()) {
            Some(node) => (node.bounds, node.painter.clone()),
            None => return,
        };
        let Some(painter) = painter else {
            return;
        };
        let mut canvas = RecordingCanvas::new(bounds, 96);
        painter(&mut canvas);
        if let Some(node) = self.state.borrow_mut().nodes.get_mut(&id.raw()) {
            node.ops = canvas.ops;
        }
    }

    /// Whether a node with `id` still exists.
    pub fn has_node(&self, id: WidgetId) -> bool {
        self.state.borrow().nodes.contains_key(&id.raw())
    }

    /// The widget `id` was created under, or `None` for a node parented to
    /// the window (or one that does not exist).
    pub fn parent_of(&self, id: WidgetId) -> Option<WidgetId> {
        match self.state.borrow().nodes.get(&id.raw())?.parent {
            ParentRef::Widget(parent) => Some(parent),
            ParentRef::Window(_) => None,
        }
    }

    /// How many batched move calls were made.
    pub fn move_calls(&self) -> u32 {
        self.state.borrow().moves
    }

    /// How many invalidations were requested.
    pub fn invalidations(&self) -> u32 {
        self.state.borrow().invalidations
    }

    /// Whether `widget` currently has the focus.
    pub fn focused(&self) -> Option<WidgetId> {
        self.state.borrow().focused
    }

    /// The clip last set on `id` with [`Backend::set_clip`], if any.
    ///
    /// [`Backend::set_clip`]: super::Backend::set_clip
    pub fn clip(&self, id: WidgetId) -> Option<Rect> {
        self.state
            .borrow()
            .nodes
            .get(&id.raw())
            .and_then(|node| node.clip)
    }

    /// Whether `id` was created as a transient popup surface.
    pub fn is_popup(&self, id: WidgetId) -> bool {
        self.state
            .borrow()
            .nodes
            .get(&id.raw())
            .is_some_and(|node| node.popup)
    }

    /// The node that currently holds the pointer lock, if any.
    pub fn pointer_lock(&self) -> Option<WidgetId> {
        self.state.borrow().pointer_lock
    }

    /// The node the pointer is currently captured by, if any.
    pub fn captured(&self) -> Option<WidgetId> {
        self.state.borrow().captured
    }

    /// Delivers `event` to `target` through `window`'s sink, as a backend
    /// would after decoding native input.
    pub fn inject(&self, window: WindowId, target: WidgetId, event: Event) -> bool {
        let sink = self
            .state
            .borrow()
            .windows
            .get(&window.raw())
            .and_then(|w| w.sink.clone());
        match sink {
            Some(sink) => sink.deliver(target, &event),
            None => false,
        }
    }

    /// Resizes `window`'s client area and delivers the window-level
    /// [`Event::Resize`], as a backend does after the platform resizes it.
    pub fn resize_window(&self, window: WindowId, width: i32, height: i32) {
        if let Some(w) = self.state.borrow_mut().windows.get_mut(&window.raw()) {
            w.client = Rect::new(0, 0, width, height);
        }
        self.inject(window, WidgetId::NONE, Event::Resize { width, height });
    }

    /// Changes `window`'s DPI and delivers the window-level
    /// [`Event::DpiChanged`].
    pub fn set_window_dpi(&self, window: WindowId, dpi: u32) {
        let client = {
            let mut state = self.state.borrow_mut();
            let Some(w) = state.windows.get_mut(&window.raw()) else {
                return;
            };
            w.dpi = dpi;
            w.client
        };
        self.inject(
            window,
            WidgetId::NONE,
            Event::DpiChanged {
                dpi,
                suggested: client,
            },
        );
    }

    /// The title `window` was opened with.
    pub fn window_title(&self, window: WindowId) -> Option<String> {
        self.state
            .borrow()
            .windows
            .get(&window.raw())
            .map(|w| w.title.clone())
    }

    /// The icon last set on `window`, if any.
    pub fn window_icon(&self, window: WindowId) -> Option<WindowIcon> {
        self.state
            .borrow()
            .windows
            .get(&window.raw())
            .and_then(|w| w.icon.clone())
    }

    /// The theme last applied to `window`.
    pub fn window_theme(&self, window: WindowId) -> Option<Theme> {
        self.state
            .borrow()
            .windows
            .get(&window.raw())
            .map(|w| w.theme)
    }

    /// Whether `window` is currently enabled.
    pub fn window_enabled(&self, window: WindowId) -> bool {
        self.state
            .borrow()
            .windows
            .get(&window.raw())
            .is_some_and(|w| w.enabled)
    }

    /// How many times `window` was woken.
    pub fn wakes(&self, window: WindowId) -> u32 {
        self.state
            .borrow()
            .windows
            .get(&window.raw())
            .map_or(0, |w| w.wakes)
    }

    /// Delivers each wake `window` asked for since the last pump as an
    /// [`Event::Wake`], as a backend's loop does, until none are pending (a
    /// wake handled here may ask for another). Returns how many it delivered.
    pub fn pump_wakes(&self, window: WindowId) -> u32 {
        let mut delivered = 0;
        loop {
            let pending = self
                .state
                .borrow_mut()
                .windows
                .get_mut(&window.raw())
                .map_or(0, |w| std::mem::take(&mut w.pending_wakes));
            if pending == 0 {
                return delivered;
            }
            for _ in 0..pending {
                self.inject(window, WidgetId::NONE, Event::Wake);
                delivered += 1;
            }
        }
    }

    fn size(spec: &PlatformSpec) -> Rect {
        Rect::new(
            0,
            0,
            spec.width.to_px(96).value(),
            spec.height.to_px(96).value(),
        )
    }
}

/// Removes every node whose parent chain no longer exists: a window that was
/// closed, or a node that was destroyed.
fn remove_orphans(state: &mut State) {
    loop {
        let doomed: Vec<u64> = state
            .nodes
            .iter()
            .filter(|(_, node)| match node.parent {
                ParentRef::Window(window) => !state.windows.contains_key(&window.raw()),
                ParentRef::Widget(parent) => !state.nodes.contains_key(&parent.raw()),
            })
            .map(|(id, _)| *id)
            .collect();
        if doomed.is_empty() {
            break;
        }
        for id in doomed {
            state.nodes.remove(&id);
        }
    }
}

impl Default for HeadlessBackend {
    fn default() -> HeadlessBackend {
        HeadlessBackend::new()
    }
}
