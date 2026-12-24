#![forbid(unsafe_code)]

//! Where the keyboard focus came from, read off the `SetFocus` and `KillFocus`
//! events every backend sends.
//!
//! A backend moves the focus before a press reaches the node pressed, so a
//! transient surface (a menu) cannot ask who held it: it asks here.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use crate::backend::{Event, WidgetId};

/// The focus history of one window, shared by the apps embedded in it.
#[derive(Default)]
pub(crate) struct FocusTrail {
    /// The node last told `SetFocus` and not yet `KillFocus`.
    current: Cell<Option<WidgetId>>,
    /// The node that lost the focus and whose successor is not known yet.
    lost: Cell<Option<WidgetId>>,
    /// The node `current` took the focus from.
    from: Cell<Option<WidgetId>>,
    /// Transient nodes, and the node each one stands in for.
    homes: RefCell<HashMap<u64, Option<WidgetId>>>,
}

impl FocusTrail {
    /// Follows the focus as `event` is delivered to `id`.
    pub(crate) fn observe(&self, id: WidgetId, event: &Event) {
        match event {
            Event::KillFocus => {
                if self.current.get() == Some(id) {
                    self.current.set(None);
                }
                self.lost.set(Some(id));
            }
            // A node told again that it has the focus took it from nobody new.
            Event::SetFocus if self.current.get() != Some(id) => {
                self.from.set(self.lost.take());
                self.current.set(Some(id));
            }
            _ => {}
        }
    }

    /// The node the present holder took the focus from, resolved as
    /// [`home`](FocusTrail::home) does.
    pub(crate) fn came_from(&self) -> Option<WidgetId> {
        self.from.get().and_then(|id| self.home(id))
    }

    /// The node `id` stands in for, or `id` itself for an ordinary node.
    pub(crate) fn home(&self, id: WidgetId) -> Option<WidgetId> {
        match self.homes.borrow().get(&id.raw()) {
            Some(home) => *home,
            None => Some(id),
        }
    }

    /// Records that the focus on `node`, a transient one, belongs to `home`.
    pub(crate) fn set_home(&self, node: WidgetId, home: Option<WidgetId>) {
        self.homes.borrow_mut().insert(node.raw(), home);
    }

    /// Forgets that `node` stands in for another.
    pub(crate) fn forget(&self, node: WidgetId) {
        self.homes.borrow_mut().remove(&node.raw());
    }
}
