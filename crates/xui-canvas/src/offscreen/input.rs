#![forbid(unsafe_code)]

//! Input into an offscreen window, delivered as the windowed backend delivers
//! it: the pointer leaving a node tells that node (`MouseLeave`), a press moves
//! the keyboard focus to the node it lands on (`KillFocus` to the old holder,
//! `SetFocus` to the new one; a press on bare window takes it from a popup),
//! `Event::MouseLeave` and `Event::Activate` stand for the pointer leaving the
//! window and the window's activation changing, and `Backend::focus` moves the
//! focus as a press does, so a test sees the focus rings, carets and hover
//! states of a real session.

use xui_core::Point;
use xui_core::backend::{Backend, Event, WidgetId, WindowId};

use super::OffscreenBackend;
use super::geometry::translate;
use crate::geometry::{absolute_bounds, hit_test};
use crate::scene::tab_press;

impl OffscreenBackend {
    /// Sends `event` to `target`'s window sink, then marks `target`'s place
    /// stale when the event is one that can change how it looks, so a widget
    /// that forgets to invalidate cannot leave old pixels behind (see
    /// `Scene::mark_after`).
    pub(crate) fn deliver(&self, window: WindowId, target: WidgetId, event: &Event) -> bool {
        let sink = self
            .windows
            .borrow()
            .get(&window.raw())
            .and_then(|entry| entry.sink.clone());
        let handled = sink.is_some_and(|sink| sink.deliver(target, event));
        self.nodes.borrow_mut().mark_after(target, event);
        handled
    }

    /// Delivers a positionless event to the focused node of `window`, or to no
    /// node when none is focused there, so the app's shortcut hook still sees
    /// a key.
    fn inject_to_focus(&self, window: WindowId, event: &Event) -> bool {
        let focused = self.focused_in(window);
        // Tab moves the focus, unless its holder keeps Tab for itself.
        if let Some(backwards) = tab_press(event) {
            let next = self
                .nodes
                .borrow()
                .tab_destination(window, focused, backwards);
            if let Some(next) = next {
                self.focus_node(next);
                return true;
            }
        }
        let target = focused.unwrap_or(WidgetId::NONE);
        self.deliver(window, target, event)
    }

    /// Moves the keyboard focus of its window to `id`: the old holder gets `KillFocus`, `id`
    /// gets `SetFocus`. This is `Backend::focus`.
    pub(super) fn focus_node(&self, id: WidgetId) {
        let Some(window) = self.nodes.borrow().window_of(id) else {
            return;
        };
        let previous = self.replace_focus(window, Some(id));
        self.kill_focus(window, previous, id);
        self.deliver(window, id, &Event::SetFocus);
    }

    /// Tells `previous`, the node that held the focus, that `id` took it.
    fn kill_focus(&self, window: WindowId, previous: Option<WidgetId>, id: WidgetId) {
        let previous = previous.filter(|previous| *previous != id);
        let there = previous.filter(|previous| self.nodes.borrow().contains(*previous));
        if let Some(previous) = there {
            self.deliver(window, previous, &Event::KillFocus);
        }
    }

    /// A press on bare window, where no node can take the focus: a popup
    /// surface of `window` that holds it loses it (`KillFocus`), as a press
    /// outside the popup dismisses it. Any other holder keeps the focus.
    fn dismiss_popup_focus(&self, window: WindowId) {
        let is_popup = |id: &WidgetId| self.nodes.borrow().get(*id).is_some_and(|n| n.popup);
        let popup = self.focused_in(window).filter(is_popup);
        if let Some(popup) = popup {
            self.replace_focus(window, None);
            self.deliver(window, popup, &Event::KillFocus);
        }
    }

    /// The press of a pointer button on `id`: a window system focuses the node
    /// it lands on before the node sees the press, and a node that already has
    /// the focus is not told again.
    fn focus_on_press(&self, window: WindowId, id: WidgetId) {
        let previous = self.replace_focus(window, Some(id));
        self.kill_focus(window, previous, id);
        if previous != Some(id) {
            self.deliver(window, id, &Event::SetFocus);
        }
    }

    /// The pointer is now over `target` (or over nothing): the node it was
    /// over before is told it left. Returns whether that node consumed it.
    fn set_hover(&self, window: WindowId, target: Option<WidgetId>) -> bool {
        let previous = self
            .windows
            .borrow_mut()
            .get_mut(&window.raw())
            .and_then(|entry| std::mem::replace(&mut entry.hover, target));
        let Some(previous) = previous.filter(|previous| Some(*previous) != target) else {
            return false;
        };
        let exists = self.nodes.borrow().contains(previous);
        exists && self.deliver(window, previous, &Event::MouseLeave)
    }

    /// Records whether the pointer is outside `window`.
    fn set_outside(&self, window: WindowId, outside: bool) {
        if let Some(entry) = self.windows.borrow_mut().get_mut(&window.raw()) {
            entry.pointer_outside = outside;
        }
    }

    /// Tells the hovered node that the pointer left, if it is outside `window`
    /// and no node holds the capture. Returns whether the node consumed it.
    fn drop_hover_outside(&self, window: WindowId) -> bool {
        let outside = self
            .windows
            .borrow()
            .get(&window.raw())
            .is_some_and(|entry| entry.pointer_outside);
        let captured = self.captured.borrow().is_some();
        outside && !captured && self.set_hover(window, None)
    }

    /// The window was activated or deactivated: the window is told, then the
    /// node that has the focus, once a popup that held it is dismissed.
    fn activation_changed(&self, window: WindowId, event: &Event) -> bool {
        if matches!(event, Event::Activate { active: false, .. }) {
            self.dismiss_popup_focus(window);
        }
        let handled = self.deliver(window, WidgetId::NONE, event);
        let holder = self.focused_in(window);
        holder.is_some_and(|holder| self.deliver(window, holder, event)) || handled
    }

    /// Delivers `event` as a window system would, returning whether it was
    /// consumed.
    ///
    /// A pointer event goes to the topmost node under its position, and a
    /// captured node receives every pointer move and release, even outside its
    /// bounds. A move over a different node first tells the node it left
    /// (`MouseLeave`), and a press first moves the keyboard focus to the node
    /// it lands on (`KillFocus`, `SetFocus`), as the windowed backend does. A
    /// positionless input event (a key or a character) goes to the focused
    /// node in `window`, if any.
    ///
    /// `MouseLeave` is the pointer leaving the window: the node under it is
    /// told, but during a capture only once a button is released with the
    /// pointer still outside. `Activate` goes to the window and to its focused
    /// node, and a deactivation dismisses a popup that holds the focus.
    ///
    /// Any other positionless event (`Frame`, `Timer`, `Wake`, `Close`,
    /// `Resize`, ...) is about the window, not a node: it goes to the window
    /// (`WidgetId::NONE`) whatever has the focus, as the windowed backend
    /// delivers it.
    pub fn inject(&self, window: WindowId, event: Event) -> bool {
        let handled = self.route(window, event);
        if matches!(event, Event::MouseUp { .. }) {
            self.drop_hover_outside(window);
        }
        handled
    }

    /// [`OffscreenBackend::inject`] for a button or the wheel while `id` has locked
    /// the pointer: it is for that node wherever the pointer stands, unless
    /// another holds the capture.
    #[cfg(any(
        test,
        all(feature = "web-backend", target_arch = "wasm32", target_os = "unknown")
    ))]
    pub(crate) fn inject_locked(&self, window: WindowId, id: WidgetId, event: Event) -> bool {
        let captured = self.captured.borrow().is_some();
        let bounds = absolute_bounds(&self.nodes.borrow(), id);
        let (Some((x, y)), Some(bounds), false) = (event.position(), bounds, captured) else {
            return self.inject(window, event);
        };
        if matches!(
            event,
            Event::MouseDown { .. } | Event::MouseDoubleClick { .. }
        ) {
            self.focus_on_press(window, id);
        }
        let event = translate(event, x - bounds.left, y - bounds.top);
        self.deliver(window, id, &event)
    }

    /// Delivers `event` to the node or the window it is for.
    fn route(&self, window: WindowId, event: Event) -> bool {
        let captured = *self.captured.borrow();
        let Some((x, y)) = event.position() else {
            return match event {
                Event::MouseLeave => {
                    self.set_outside(window, true);
                    self.drop_hover_outside(window)
                }
                Event::Activate { .. } => self.activation_changed(window, &event),
                _ if event.is_input() => self.inject_to_focus(window, &event),
                _ => self.deliver(window, WidgetId::NONE, &event),
            };
        };
        if matches!(event, Event::MouseMove { .. })
            && self.client_rect(window).contains(Point::new(x, y))
        {
            self.set_outside(window, false);
        }
        let target = match captured {
            Some(id) => {
                let nodes = self.nodes.borrow();
                let abs = absolute_bounds(&nodes, id);
                abs.map(|abs| (id, x - abs.left, y - abs.top))
            }
            None => hit_test(&self.nodes.borrow(), window, x, y),
        };
        if matches!(event, Event::MouseMove { .. }) && captured.is_none() {
            self.set_hover(window, target.map(|(id, _, _)| id));
        }
        let Some((target, lx, ly)) = target else {
            if matches!(
                event,
                Event::MouseDown { .. } | Event::MouseDoubleClick { .. }
            ) && captured.is_none()
            {
                self.dismiss_popup_focus(window);
            }
            return false;
        };
        if matches!(
            event,
            Event::MouseDown { .. } | Event::MouseDoubleClick { .. }
        ) {
            self.focus_on_press(window, target);
        }
        let event = translate(event, lx, ly);
        self.deliver(window, target, &event)
    }
}
