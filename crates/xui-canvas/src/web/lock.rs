#![forbid(unsafe_code)]

//! The pointer's lock, which the browser grants, refuses and takes away later than it
//! is asked: a node holds it only once the browser says so.

use std::cell::Cell;

use xui_core::backend::{Event, WidgetId, WindowId};

use super::{Page, dom};

/// Who wants the pointer, and what the browser made of it.
#[derive(Default)]
pub(super) struct Lock {
    /// The node that asked for it and has not given it back.
    wanted: Cell<Option<WidgetId>>,
    /// Whether the browser has locked the pointer.
    held: Cell<bool>,
    /// Whether it was asked to let go and has not yet.
    leaving: Cell<bool>,
}

impl Lock {
    /// The node that has the pointer to itself.
    pub(super) fn holder(&self) -> Option<WidgetId> {
        self.wanted
            .get()
            .filter(|_| self.held.get() && !self.leaving.get())
    }

    /// The browser says whether the pointer is locked now. Returns the node that lost
    /// it without having asked for that, as with Escape.
    fn changed(&self, held: bool) -> Option<WidgetId> {
        let asked = self.leaving.replace(false);
        self.held.set(held);
        // Asked to let go, it may have been asked for again meanwhile.
        if held || asked {
            None
        } else {
            self.wanted.take()
        }
    }
}

fn let_go() {
    if let Ok(document) = dom::document() {
        document.exit_pointer_lock();
    }
}

impl Page {
    /// Locks the pointer for `id`, which the browser grants while a click is
    /// handled.
    pub(super) fn lock_pointer(&self, id: WidgetId) {
        let place = self.inner.surface_place(id);
        let window = place.and_then(|(window, _, _)| self.window(window.raw()));
        if let Some(window) = window {
            self.lock.wanted.set(Some(id));
            window.canvas.request_pointer_lock();
        }
    }

    /// Gives the pointer back if `id` has it, as the node asks.
    pub(super) fn unlock_pointer(&self, id: WidgetId) {
        if self.lock.wanted.get() != Some(id) {
            return;
        }
        self.lock.wanted.set(None);
        // One that is not granted yet is given back when it is.
        if self.lock.held.get() {
            self.lock.leaving.set(true);
            let_go();
        }
    }

    /// Gives the pointer back if the node that has it is gone.
    pub(super) fn forget_lock(&self) {
        let wanted = self.lock.wanted.get();
        if let Some(id) = wanted.filter(|id| self.inner.surface_place(*id).is_none()) {
            self.unlock_pointer(id);
        }
    }

    /// The browser says that the lock came or went.
    pub(super) fn lock_changed(&self) {
        let held = dom::document().is_ok_and(|page| page.pointer_lock_element().is_some());
        let lost = self.lock.changed(held);
        if held && self.lock.wanted.get().is_none() {
            self.lock.leaving.set(true);
            let_go();
        }
        self.tell_lost(lost);
    }

    /// The browser does not grant the lock.
    pub(super) fn lock_refused(&self) {
        if !self.lock.held.get() {
            self.tell_lost(self.lock.wanted.take());
        }
    }

    fn tell_lost(&self, lost: Option<WidgetId>) {
        let window = lost.and_then(|id| Some((id, self.inner.surface_place(id)?.0)));
        if let Some((id, window)) = window {
            self.inner.deliver(window, id, &Event::PointerLockLost);
            self.ask_for_frame();
        }
    }

    /// Delivers a button or the wheel: to the node that locked the pointer, or as
    /// always.
    pub(super) fn point(&self, window: WindowId, event: Event) {
        match self.lock.holder() {
            Some(id) => {
                self.inner.inject_locked(window, id, event);
                self.ask_for_frame();
            }
            None => {
                self.inject(window, event);
            }
        }
    }
}
