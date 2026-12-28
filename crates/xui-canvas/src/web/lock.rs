#![forbid(unsafe_code)]

//! The pointer's lock in the page; [`Lock`](super::lock_state::Lock) knows who has it.

use wasm_bindgen::JsCast;
use xui_core::backend::{Event, WidgetId, WindowId};

use super::lock_state::Then;
use super::{Page, dom};

impl Page {
    /// Locks the pointer for `id`, which the browser grants while a click is
    /// handled.
    pub(super) fn lock_pointer(&self, id: WidgetId) {
        let place = self.inner.surface_place(id);
        let window = place.and_then(|(window, _, _)| self.window(window.raw()));
        let Some(window) = window else {
            return;
        };
        self.lock.want(id);
        // Called by name: some browsers return a promise, which the binding drops. Its
        // refusal comes as an event, too, and would be reported as an error.
        let ask = js_sys::Reflect::get(&window.canvas, &"requestPointerLock".into()).ok();
        let ask = ask.and_then(|ask| ask.dyn_into::<js_sys::Function>().ok());
        let asked = ask.and_then(|ask| ask.call0(&window.canvas).ok());
        let promise = asked.and_then(|asked| asked.dyn_into::<js_sys::Promise>().ok());
        if let (Some(promise), Some(calls)) = (promise, &*self.calls.borrow()) {
            let _ = promise.catch(&calls.refused);
        }
    }

    /// Gives the pointer back if `id` has it, as the node asks.
    pub(super) fn unlock_pointer(&self, id: WidgetId) {
        self.follow_lock(self.lock.give_back(id));
    }

    /// Gives the pointer back if the node that has it is gone.
    pub(super) fn forget_lock(&self) {
        let wanted = self.lock.wanted();
        if let Some(id) = wanted.filter(|id| self.inner.surface_place(*id).is_none()) {
            self.unlock_pointer(id);
        }
    }

    /// The browser says that the lock came or went.
    pub(super) fn lock_changed(&self) {
        let held = dom::document().is_ok_and(|page| page.pointer_lock_element().is_some());
        self.follow_lock(self.lock.changed(held));
    }

    /// The browser does not grant the lock.
    pub(super) fn lock_refused(&self) {
        self.follow_lock(self.lock.refused());
    }

    fn follow_lock(&self, then: Then) {
        match then {
            Then::Nothing => {}
            Then::LetGo => {
                if let Ok(document) = dom::document() {
                    document.exit_pointer_lock();
                }
            }
            Then::Tell(id) => {
                if let Some((window, _, _)) = self.inner.surface_place(id) {
                    self.inner.deliver(window, id, &Event::PointerLockLost);
                    self.ask_for_frame();
                }
            }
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
