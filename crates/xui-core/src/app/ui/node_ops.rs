#![forbid(unsafe_code)]

//! [`Ui`](super::Ui)'s node and widget operations: create, destroy, move, show
//! and configure a node. Split from `ui.rs` so both files stay under the size
//! limit.

use crate::backend::{
    Cursor, FileDialogOutcome, FileDialogRequest, NodeSpec, Painter, ParentRef, Result,
    TextMetrics, TextStyle, WidgetId,
};
use crate::geometry::Rect;
use std::rc::Rc;

use super::Ui;
use crate::app::LayoutHook;

impl<M: 'static> Ui<M> {
    /// Creates a node from `spec`, parented to the container this handle is
    /// scoped to, or to the window.
    pub fn create_node(&self, spec: &NodeSpec) -> Result<WidgetId> {
        let place = self.core.place().map(|place| place.node());
        match self.parent.or(place) {
            Some(parent) => self.create_child(parent, spec),
            None => {
                let window = ParentRef::Window(self.core.window());
                self.core.backend().create(window, spec)
            }
        }
    }

    /// Creates a node inside the container `parent`.
    pub fn create_child(&self, parent: WidgetId, spec: &NodeSpec) -> Result<WidgetId> {
        let backend = self.core.backend();
        let id = backend.create(ParentRef::Widget(parent), spec)?;
        // A popup belongs over everything.
        if !spec.popup {
            self.tell_covered(id);
        }
        Ok(id)
    }

    /// Tells the containers `id` is in, whatever app they belong to, that it
    /// now lies over what they hold.
    pub(crate) fn tell_covered(&self, id: WidgetId) {
        let backend = self.core.backend();
        if let Some(parent) = backend.parent(id) {
            let creations = self.core.router().creations();
            creations.tell(parent, |id| backend.parent(id));
        }
    }

    /// Destroys a node and every node inside it, and forgets its event mapper.
    ///
    /// Unregistering first matters: a mapper captures the `Ui` (and so the
    /// `Core`), and leaving it in the router would keep the whole window alive.
    pub fn destroy(&self, id: WidgetId) {
        self.core.router().unregister(id);
        self.core.motion().cancel(id);
        self.core.set_hidden(id, false);
        self.core.set_disabled(id, false);
        self.core.backend().destroy(id);
    }

    /// Moves several nodes as one batch.
    pub fn apply_moves(&self, moves: &[(WidgetId, Rect)]) {
        self.core.backend().apply_moves(self.core.window(), moves);
    }

    /// Shows or hides a node. A mounted layout re-flows when this changes
    /// whether the node takes part in it (a hidden node takes no space), once
    /// the event being handled is done.
    pub fn set_visible(&self, id: WidgetId, visible: bool) {
        self.core.backend().set_visible(id, visible);
        if self.core.set_hidden(id, !visible) {
            self.core.invalidate_layout();
        }
    }

    /// Shows or hides a node without recording it as hidden: a layout uses it
    /// for the content of a frame it collapsed, which shows again with the
    /// frame.
    pub(crate) fn show_node(&self, id: WidgetId, visible: bool) {
        self.core.backend().set_visible(id, visible);
    }

    /// Whether a node is shown, as last set through [`Ui::set_visible`].
    pub fn is_visible(&self, id: WidgetId) -> bool {
        !self.core.is_hidden(id)
    }

    /// Re-flows every mounted layout now.
    ///
    /// Rarely needed: window resizes and DPI changes re-flow at once, and a
    /// change that can alter a widget's natural size (its text, its
    /// visibility, the theme) marks the layouts dirty so they re-flow once
    /// the event being handled is done, before the next paint. Call it only to
    /// read a widget's new bounds within the same handler, or after changing
    /// widgets from outside the event loop (a test).
    pub fn relayout(&self) {
        self.core.run_layout_hooks();
    }

    /// Marks the window's layouts dirty, so they re-flow once the event being
    /// handled is done. A widget calls it from a setter that changes its
    /// natural size; the built-in widgets already do.
    pub fn invalidate_layout(&self) {
        self.core.invalidate_layout();
    }

    /// Adds a mounted layout, returning the token that removes it.
    pub(crate) fn add_layout_hook(&self, hook: Rc<dyn LayoutHook>) -> usize {
        self.core.add_layout_hook(hook)
    }

    /// Keeps `value` alive as long as the window.
    pub(crate) fn retain(&self, value: Box<dyn std::any::Any>) {
        self.core.retain(value);
    }

    /// Removes a relayout callback added with [`Ui::add_layout_hook`].
    pub(crate) fn remove_layout_hook(&self, token: usize) {
        self.core.remove_layout_hook(token);
    }

    /// Enables or disables a node.
    pub fn set_enabled(&self, id: WidgetId, enabled: bool) {
        self.core.backend().set_enabled(id, enabled);
        self.core.set_disabled(id, !enabled);
    }

    /// Whether a node is enabled, as last set through [`Ui::set_enabled`].
    pub fn is_enabled(&self, id: WidgetId) -> bool {
        !self.core.is_disabled(id)
    }

    /// Whether a node and everything it is nested in is shown and enabled.
    pub(crate) fn is_reachable(&self, id: WidgetId) -> bool {
        let backend = self.core.backend();
        std::iter::successors(Some(id), |id| backend.parent(*id))
            .all(|id| self.is_visible(id) && self.is_enabled(id))
    }

    /// Raises a node, with everything inside it, above every other node.
    pub fn raise(&self, id: WidgetId) {
        self.core.backend().raise(id);
    }

    /// Shows a node, with everything inside it, in an OS window of its own
    /// that floats over this one (`true`), or in this window again (`false`).
    /// Returns whether it is now where it was asked to be: a backend without
    /// such windows leaves the node where it is.
    ///
    /// Nothing else about the node changes: it keeps its parent, its state and
    /// its events, and its bounds stay relative to its parent, so they may lie
    /// outside the window. When the window moves the node stays where it is on
    /// the screen, so its bounds change, and it gets
    /// [`Event::Moved`](crate::backend::Event::Moved).
    pub fn set_detached(&self, id: WidgetId, detached: bool) -> bool {
        self.core.backend().set_detached(id, detached)
    }

    /// Whether [`Ui::set_detached`] gave this very node a window of its own.
    pub fn is_detached(&self, id: WidgetId) -> bool {
        self.core.backend().is_detached(id)
    }

    /// Where a popup that belongs to `id` can show, in the coordinates of
    /// [`Ui::window_bounds`]: the client area, or the detached node `id` is in.
    pub fn popup_area(&self, id: WidgetId) -> Rect {
        let backend = self.core.backend();
        let window = self.core.place().map(|place| place.node());
        std::iter::successors(Some(id), |id| {
            backend.parent(*id).filter(|parent| Some(*parent) != window)
        })
        .find(|id| backend.is_detached(*id))
        .map_or_else(|| self.client_rect(), |id| self.window_bounds(id))
    }

    /// Requests the pointer shape shown over a node.
    pub fn set_cursor(&self, id: WidgetId, cursor: Cursor) {
        self.core.backend().set_cursor(id, cursor);
    }

    /// Clips a node's descendants to `rect`, in the node's own coordinates;
    /// `None` clears the clip.
    pub fn set_clip(&self, id: WidgetId, rect: Option<Rect>) {
        self.core.backend().set_clip(id, rect);
    }

    /// Routes subsequent pointer moves and releases to `id`, even outside it,
    /// so a drag that began on it survives the pointer leaving.
    pub fn set_capture(&self, id: WidgetId) {
        self.core.backend().set_capture(id);
    }

    /// Releases the pointer capture taken with [`Ui::set_capture`].
    pub fn release_capture(&self) {
        self.core.backend().release_capture();
    }

    /// Locks or unlocks the pointer for `id`, for mouse-look in a custom
    /// node. While locked the cursor is hidden and confined and the node gets
    /// `Event::PointerDelta` (raw device pixels) instead of absolute moves;
    /// buttons, wheel and keys still arrive as usual. The backend ends the
    /// lock on focus loss, `Esc`, node removal and window close, sending
    /// `Event::PointerLockLost` for the first two.
    pub fn set_pointer_lock(&self, id: WidgetId, locked: bool) {
        self.core.backend().set_pointer_lock(id, locked);
    }

    /// Gives a custom node a native child window of its own (`true`), or
    /// takes it back (`false`), for a GPU API to present into: frames drawn
    /// there reach the screen without passing through the software
    /// composite. The backend makes the window when it next can; see
    /// [`Ui::native_surface`].
    pub fn set_native_surface(&self, id: WidgetId, on: bool) {
        self.core.backend().set_native_surface(id, on);
    }

    /// The native child window [`Ui::set_native_surface`] gave `id`, once the
    /// backend has made it. `None` until then, after it was taken back, and on
    /// a backend that has none, where the node draws through its painter.
    pub fn native_surface(&self, id: WidgetId) -> Option<crate::backend::NativeSurface> {
        self.core.backend().native_surface(id)
    }

    /// Gives a node the keyboard focus.
    pub fn focus(&self, id: WidgetId) {
        self.core.backend().focus(id);
    }

    /// The node that holds the keyboard focus now, if the backend can tell.
    pub fn focus_holder(&self) -> Option<WidgetId> {
        self.core.backend().focus_holder(self.core.window())
    }

    /// The node the focused one took the focus from. A menu or list is
    /// reported as the node it [stands in for](Ui::set_focus_home).
    pub(crate) fn focus_came_from(&self) -> Option<WidgetId> {
        self.core.router().trail().came_from()
    }

    /// The node the focus on `id` belongs to: `id`, unless it is transient.
    pub(crate) fn focus_home(&self, id: WidgetId) -> Option<WidgetId> {
        self.core.router().trail().home(id)
    }

    /// Records that the transient node `id` (a menu, a drop-down list) stands
    /// in for `home` while it holds the focus.
    pub(crate) fn set_focus_home(&self, id: WidgetId, home: Option<WidgetId>) {
        self.core.router().trail().set_home(id, home);
    }

    /// Replaces a node's text, and marks the layouts dirty: the node's
    /// natural size may follow its text.
    pub fn set_text(&self, id: WidgetId, text: &str) {
        self.core.backend().set_text(id, text);
        self.core.invalidate_layout();
    }

    /// A node's current text.
    pub fn text(&self, id: WidgetId) -> String {
        self.core.backend().text(id)
    }

    /// Reads the window's clipboard text, or `None` when it holds none. The
    /// backend provides the clipboard (the real one on Win32 and canvas, an
    /// in-process store otherwise).
    pub fn clipboard_text(&self) -> Option<String> {
        self.core.backend().clipboard_text()
    }

    /// Replaces the window's clipboard text.
    pub fn set_clipboard_text(&self, text: &str) {
        self.core.backend().set_clipboard_text(text);
    }

    /// A node's current bounds, in device pixels, relative to the container
    /// it is in.
    pub fn bounds(&self, id: WidgetId) -> Rect {
        self.core.backend().bounds(id)
    }

    /// A node's current bounds, in device pixels, in the window's client area
    /// whatever containers it is nested in. In an embedded app, that is the
    /// client area of the app itself.
    pub fn window_bounds(&self, id: WidgetId) -> Rect {
        let backend = self.core.backend();
        let mut bounds = backend.bounds(id);
        let window = self.core.place().map(|place| place.node());
        let within = |id| backend.parent(id).filter(|parent| Some(*parent) != window);
        let mut inside = within(id);
        while let Some(parent) = inside {
            let origin = backend.bounds(parent);
            bounds = bounds.offset(origin.left, origin.top);
            inside = within(parent);
        }
        bounds
    }

    /// Whether this handle is in design mode: its own scope or any enclosing
    /// scope (down to the window) was switched on. In design mode a widget
    /// ignores its own input, so a form editor can select and move it. The
    /// answer reflects changes made after the widget was built.
    pub fn is_design_mode(&self) -> bool {
        self.design.active()
    }

    /// Turns design mode on or off for this handle's scope: the window on the
    /// top-level handle, a container's subtree on the handle a container
    /// hands out (for example [`Panel::ui`](crate::widget::Panel::ui)).
    /// Handles scoped below inherit it; siblings outside are unaffected.
    pub fn set_design_mode(&self, on: bool) {
        self.design.set(on);
    }

    /// Schedules a repaint of a node.
    pub fn invalidate(&self, id: WidgetId) {
        self.core.backend().invalidate(id);
    }

    /// Schedules a repaint of `rect` within a node.
    pub fn invalidate_rect(&self, id: WidgetId, rect: Rect) {
        self.core.backend().invalidate_rect(id, rect);
    }

    /// Registers the draw routine for a painted node.
    pub fn set_painter(&self, id: WidgetId, painter: Painter) {
        self.core.backend().set_painter(id, painter);
    }

    /// Measures a run of text in device pixels.
    pub fn measure_text(&self, text: &str, style: &TextStyle, dpi: u32) -> TextMetrics {
        self.core.backend().measure_text(text, style, dpi)
    }

    /// A `Send + Sync` text shaper for this window's backend, usable from a
    /// worker thread that lays text out off the UI thread.
    pub fn text_shaper(&self) -> Box<dyn crate::backend::TextShaper> {
        self.core.backend().text_shaper()
    }

    /// Asks the backend for a native file picker. The default backend declines,
    /// so [`FileDialog`](crate::widget::FileDialog) falls back to its own modal.
    pub(crate) fn file_dialog(&self, request: &FileDialogRequest) -> FileDialogOutcome {
        self.core.backend().file_dialog(self.core.window(), request)
    }
}
