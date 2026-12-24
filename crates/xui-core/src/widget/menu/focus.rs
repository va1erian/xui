#![forbid(unsafe_code)]

//! The keyboard focus of a [`Menu`](super::Menu): moving it between the menu's
//! own nodes, noticing that it left, and giving it back.

use std::cell::Cell;

use super::Runtime;
use super::open::close_all;
use crate::backend::WidgetId;

/// Restores [`Runtime::moving_focus`] when a focus move ends, even by a panic.
struct FocusMove<'a> {
    flag: &'a Cell<bool>,
    previous: bool,
}

impl Drop for FocusMove<'_> {
    fn drop(&mut self) {
        self.flag.set(self.previous);
    }
}

/// Gives the keyboard focus to `id`, as the menu's own doing.
///
/// The node losing the focus is told `KillFocus`, which [`dismiss`] reads as
/// the user clicking elsewhere; the guard marks this move as the menu's own.
pub(super) fn focus_node<M: 'static>(rt: &Runtime<M>, id: WidgetId) {
    let _move = FocusMove {
        previous: rt.moving_focus.replace(true),
        flag: &rt.moving_focus,
    };
    rt.ui.focus(id);
}

/// Focuses the popup open at `depth` and repaints it.
pub(super) fn focus_level<M: 'static>(rt: &Runtime<M>, depth: usize) {
    if let Some(id) = rt.pool.borrow().get(depth).copied() {
        focus_node(rt, id);
        rt.ui.invalidate(id);
    }
}

/// Whether `id` is the menu's bar or one of its popups.
fn owns<M: 'static>(rt: &Runtime<M>, id: WidgetId) -> bool {
    rt.bar.get() == Some(id) || rt.pool.borrow().contains(&id)
}

/// Records `from` as the node to give the focus back to. The menu's own nodes
/// stand in for it, for another menu that takes the focus from this one.
pub(super) fn remember<M: 'static>(rt: &Runtime<M>, from: Option<WidgetId>) {
    let home = from.filter(|id| !owns(rt, *id));
    rt.return_focus.set(home);
    let own = rt.bar.get().into_iter();
    for id in own.chain(rt.pool.borrow().iter().copied()) {
        rt.ui.set_focus_home(id, home);
    }
}

/// [`remember`]s the present holder, as the menu opens from closed. A press on
/// the bar has moved the focus to the bar by now, which stands in for the node
/// it took it from.
pub(super) fn remember_opening<M: 'static>(rt: &Runtime<M>) {
    let holder = rt.ui.focus_holder();
    remember(rt, holder.and_then(|id| rt.ui.focus_home(id)));
}

/// Closes the menu after a command or Escape and gives the focus back, before
/// any message reaches the app, so a handler that moves the focus wins.
///
/// It gives back only what the menu still holds. A node since hidden, disabled
/// or destroyed cannot take it; the bar then keeps it, so it is not left on a
/// hidden popup. A context menu with no one to return it to keeps it there.
pub(super) fn close_and_return<M: 'static>(rt: &Runtime<M>) {
    close_all(rt);
    let held = || rt.ui.focus_holder().filter(|id| owns(rt, *id));
    if held().is_none() {
        return;
    }
    if let Some(home) = rt.return_focus.get().filter(|id| rt.ui.is_reachable(*id)) {
        focus_node(rt, home);
    }
    if let Some(bar) = rt.bar.get()
        && held().is_some_and(|id| id != bar)
    {
        focus_node(rt, bar);
    }
}

/// Closes the menu because a popup or the bar lost the keyboard focus, unless
/// it went to another of the menu's own nodes (a press on the bar, or on a
/// parent level while a submenu holds it) or the menu moved it itself.
///
/// The focus stays where it went. If it went nowhere (a press on bare window,
/// the window losing the activation), the node that had it before gets it back.
pub(super) fn dismiss<M: 'static>(rt: &Runtime<M>) {
    if rt.moving_focus.get() || rt.ui.focus_holder().is_some_and(|id| owns(rt, id)) {
        return;
    }
    let was_open = !rt.open.borrow().is_empty();
    close_all(rt);
    if was_open
        && rt.ui.focus_holder().is_none()
        && let Some(home) = rt.return_focus.get().filter(|id| rt.ui.is_reachable(*id))
    {
        focus_node(rt, home);
    }
}
