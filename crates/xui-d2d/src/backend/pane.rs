#![forbid(unsafe_code)]

//! Panes: the OS windows that show detached nodes.
//!
//! A detached node stays in the scene of its top-level window, with bounds in
//! that window's coordinates that may lie outside it. Its pane shows the same
//! coordinates from another origin, so hit tests, drags and painting work on
//! both alike. What stays fixed when the top-level window moves is the pane's
//! place on the screen, and [`Shared::sync_panes`] keeps the two in step.
//!
//! The keyboard and the mouse capture are always the top-level window's.

use std::rc::Rc;

use windows::Win32::UI::WindowsAndMessaging::{
    MA_NOACTIVATE, MA_NOACTIVATEANDEAT, WM_CLOSE, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND,
    WM_MOUSEACTIVATE, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_SETCURSOR,
    WM_SHOWWINDOW, WM_SIZE,
};
use xui_core::backend::{Event, WidgetId, WindowId};
use xui_core::geometry::Rect;

use super::Shared;
use super::handler::{HTCLIENT, WM_MOUSELEAVE, button_event, high, low, wheel_event};
use super::scene::intersect;
use crate::sys::gfx::Target;
use crate::sys::pane as sys;
use crate::sys::window::{self, Hwnd, Msg};

/// The window of one detached node.
pub(super) struct Pane {
    pub(super) window: WindowId,
    pub(super) hwnd: Hwnd,
    /// Created lazily, and again after a lost device.
    pub(super) target: Option<Rc<Target>>,
    /// Where it is, in screen pixels.
    place: Rect,
    shown: bool,
    /// Whether a `WM_MOUSELEAVE` is already requested.
    pub(super) tracking: bool,
}

/// What puts the panes of a window out of step with their nodes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Change<'a> {
    /// These nodes were given new bounds.
    Moved(&'a [WidgetId]),
    /// The top-level window moved, was shown or was hidden.
    Window,
    /// The monitors changed, so a pane may be on none.
    Monitors,
}

impl Shared {
    /// Gives `id` a pane, or takes it back; whether it has one if `on`, and
    /// has none otherwise.
    pub(super) fn set_detached(&self, id: WidgetId, on: bool) -> bool {
        let Some(window) = self.window_of(id) else {
            return false;
        };
        if self.panes.borrow().contains_key(&id) == on {
            return true;
        }
        // What the window that has it now shows of it goes.
        self.invalidate_subtree(id);
        if on {
            let Some(pane) = self.make_pane(id, window) else {
                return false;
            };
            self.panes.borrow_mut().insert(id, pane);
            self.mark_detached(id, true);
            self.adopt_surfaces(window);
            self.sync_panes(window, Change::Moved(&[id]));
            self.stack_panes(window);
        } else {
            self.mark_detached(id, false);
            self.adopt_surfaces(window);
            self.drop_pane(id);
            self.invalidate_subtree(id);
        }
        self.place_surfaces(window);
        true
    }

    /// Whether any node of `window` is detached.
    pub(super) fn has_panes(&self, window: WindowId) -> bool {
        self.panes
            .borrow()
            .values()
            .any(|pane| pane.window == window)
    }

    pub(super) fn is_detached(&self, id: WidgetId) -> bool {
        self.panes.borrow().contains_key(&id)
    }

    fn mark_detached(&self, id: WidgetId, detached: bool) {
        if let Some(node) = self.scene.borrow_mut().get_mut(id) {
            node.detached = detached;
        }
    }

    fn make_pane(&self, id: WidgetId, window: WindowId) -> Option<Pane> {
        let owner = self.hwnd_of(window)?;
        let this = self.this.clone();
        let handler: window::Handler = Rc::new(move |hwnd, msg| {
            this.upgrade()
                .and_then(|shared| shared.handle_pane(id, window, hwnd, msg))
        });
        Some(Pane {
            window,
            hwnd: sys::create(owner, handler)?,
            target: None,
            place: Rect::default(),
            shown: false,
            tracking: false,
        })
    }

    /// Destroys the pane of `id`, if it has one.
    pub(super) fn drop_pane(&self, id: WidgetId) {
        // Out of the borrow: the window hears of its own destruction.
        let pane = self.panes.borrow_mut().remove(&id);
        if let Some(pane) = pane {
            drop(pane.target);
            window::destroy(pane.hwnd);
        }
    }

    /// Forgets the panes of `window`, which Windows destroys with it.
    pub(super) fn forget_panes(&self, window: WindowId) {
        self.panes
            .borrow_mut()
            .retain(|_, pane| pane.window != window);
    }

    /// The panes of `window` in paint order, bottom first.
    fn panes_of(&self, window: WindowId) -> Vec<WidgetId> {
        let mut ids: Vec<WidgetId> = self
            .panes
            .borrow()
            .iter()
            .filter(|(_, pane)| pane.window == window)
            .map(|(id, _)| *id)
            .collect();
        self.scene.borrow().sort_by_paint_order(&mut ids);
        ids
    }

    /// Brings the panes of `window` and their nodes back in step after
    /// `change`: a node that was moved takes its pane along, and otherwise the
    /// pane stays and its node gets the bounds it has there. Shows the panes
    /// whose nodes show, on a monitor, and hides those that lie over a dialog,
    /// which they would be under in the window.
    pub(super) fn sync_panes(&self, window: WindowId, change: Change<'_>) {
        if self.panes.borrow().is_empty() {
            return;
        }
        let ids = self.panes_of(window);
        let Some((hwnd, origin, settled)) = self
            .windows
            .borrow()
            .get(&window.raw())
            .map(|state| (state.hwnd, state.origin, state.shown))
        else {
            return;
        };
        let open = settled && !sys::is_minimized(hwnd);
        let client = self.client_of(window);
        let mut hidden = Vec::new();
        let mut places = Vec::new();
        let mut told = Vec::new();
        for id in ids {
            let mut scene = self.scene.borrow_mut();
            let mut panes = self.panes.borrow_mut();
            let (Some(pane), Some(bounds)) = (panes.get_mut(&id), scene.absolute_bounds(id)) else {
                continue;
            };
            let asked = bounds.offset(origin.0, origin.1);
            // Until the window is first shown, it is still being put in place
            // and takes its panes along.
            let moved = !settled || matches!(change, Change::Moved(ids) if ids.contains(&id));
            let mut place = if moved {
                asked
            } else {
                let (left, top) = (pane.place.left, pane.place.top);
                Rect::new(left, top, left + asked.width(), top + asked.height())
            };
            let covers =
                |dialog: Rect| !intersect(dialog.offset(origin.0, origin.1), place).is_empty();
            let shown = open
                && !asked.is_empty()
                && scene.effectively_visible(id)
                && !scene.blocker(id, client).is_some_and(covers);
            let dragged = self.captured.get().is_some();
            if shown && (!pane.shown || change == Change::Monitors || (moved && !dragged)) {
                place = sys::on_screen(place);
            }
            let (dx, dy) = (place.left - asked.left, place.top - asked.top);
            if (dx, dy) != (0, 0)
                && let Some(node) = scene.get_mut(id)
            {
                node.bounds = node.bounds.offset(dx, dy);
                told.push(id);
            }
            let to = (place != pane.place).then_some(place);
            let show = (shown != pane.shown).then_some(shown);
            (pane.place, pane.shown) = (place, shown);
            if show == Some(false) {
                hidden.push(id);
            }
            if to.is_some() || show.is_some() {
                places.push((pane.hwnd, to, show));
            }
        }
        // Nothing is borrowed from here on: both calls come back.
        for (hwnd, to, show) in places {
            sys::place(hwnd, to, show);
        }
        for id in hidden {
            // A window hidden under the pointer need not hear that it left.
            self.leave(window, Some(id));
        }
        for id in told {
            self.deliver(window, id, &Event::Moved);
        }
    }

    /// Puts the panes of `window` over one another as their nodes are painted.
    pub(super) fn stack_panes(&self, window: WindowId) {
        let ids = self.panes_of(window);
        if ids.len() < 2 {
            return;
        }
        let order: Vec<Hwnd> = {
            let panes = self.panes.borrow();
            ids.iter()
                .filter_map(|id| Some(panes.get(id)?.hwnd))
                .collect()
        };
        sys::stack(&order);
    }

    /// The pane of `window` under a screen point.
    pub(super) fn pane_at(&self, window: WindowId, x: i32, y: i32) -> Option<WidgetId> {
        let panes = self.panes.borrow();
        let mut own = panes.iter().filter(|(_, pane)| pane.window == window);
        own.find(|(_, pane)| sys::is_at(pane.hwnd, x, y))
            .map(|(id, _)| *id)
    }

    /// The window-coordinate position of what `host` shows at its corner.
    pub(super) fn origin_of(&self, host: Option<WidgetId>) -> (i32, i32) {
        host.and_then(|id| self.scene.borrow().absolute_bounds(id))
            .map_or((0, 0), |bounds| (bounds.left, bounds.top))
    }

    /// The OS window that shows `id`.
    pub(super) fn hwnd_showing(&self, id: WidgetId) -> Option<Hwnd> {
        let (window, host) = {
            let scene = self.scene.borrow();
            (scene.window_of(id)?, scene.host_of(id))
        };
        match host {
            Some(host) => Some(self.panes.borrow().get(&host)?.hwnd),
            None => self.hwnd_of(window),
        }
    }

    /// Whether an open dialog in `window` keeps input from the pane of `host`.
    pub(super) fn is_blocked(&self, window: WindowId, host: Option<WidgetId>) -> bool {
        let client = self.client_of(window);
        host.is_some_and(|host| self.scene.borrow().blocker(host, client).is_some())
    }

    /// Handles one message of the pane of `id`; `None` leaves it to Windows.
    fn handle_pane(&self, id: WidgetId, window: WindowId, hwnd: Hwnd, msg: Msg) -> Option<isize> {
        let owner = self.hwnd_of(window)?;
        let host = Some(id);
        match msg.id {
            WM_ERASEBKGND => return Some(1),
            WM_PAINT => {
                window::paint(hwnd, |dirty| self.paint_dirty(window, host, dirty));
                return Some(0);
            }
            WM_SIZE => {
                self.resize_pane(window, id, low(msg.lparam), high(msg.lparam));
                window::invalidate(hwnd, None);
                return Some(0);
            }
            // The user closes a detached node with what the app put in it, and
            // it has the DPI of the window it belongs to on every monitor.
            WM_CLOSE | WM_DPICHANGED => return Some(0),
            // Windows shows the owned windows of one it restores, even one
            // whose node was hidden meanwhile: `sync_panes` sees to both.
            WM_SHOWWINDOW if msg.lparam != 0 => return Some(0),
            // Also under a modal window, or it would never be asked for again.
            WM_MOUSELEAVE => {
                self.parent_left(window, host, hwnd);
                return Some(0);
            }
            WM_DESTROY => {
                self.panes.borrow_mut().remove(&id);
                return None;
            }
            _ => {}
        }
        if !sys::is_enabled(owner) {
            // As the window it belongs to, it is inert under a modal window.
            return (msg.id == WM_MOUSEACTIVATE).then_some(MA_NOACTIVATEANDEAT as isize);
        }
        let modifiers = window::modifiers();
        let (left, top) = self.origin_of(host);
        let (x, y) = (low(msg.lparam) + left, high(msg.lparam) + top);
        if let Some(event) = button_event(msg, x, y, modifiers) {
            self.pointer_in(window, host, event);
            return Some(0);
        }
        match msg.id {
            WM_MOUSEACTIVATE => {
                sys::activate(owner);
                Some(MA_NOACTIVATE as isize)
            }
            WM_MOUSEMOVE => {
                self.track_leave(window, host, hwnd);
                self.pointer_in(window, host, Event::MouseMove { x, y, modifiers });
                Some(0)
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                // The wheel reports screen coordinates.
                let (x, y) = window::screen_to_client(hwnd, low(msg.lparam), high(msg.lparam));
                let event = wheel_event(msg, x + left, y + top, modifiers);
                self.pointer_in(window, host, event);
                Some(0)
            }
            WM_SETCURSOR if low(msg.lparam) as isize == HTCLIENT => self.on_set_cursor(window),
            _ => None,
        }
    }

    fn resize_pane(&self, window: WindowId, id: WidgetId, width: i32, height: i32) {
        let target = self
            .panes
            .borrow()
            .get(&id)
            .and_then(|pane| pane.target.clone());
        if let Some(target) = target
            && !target.resize(width, height)
        {
            self.drop_target(window, Some(id));
        }
    }
}

#[cfg(test)]
#[path = "pane_tests.rs"]
mod tests;
