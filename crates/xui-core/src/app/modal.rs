#![forbid(unsafe_code)]

//! Which windows are disabled behind a modal one, and when they come back.
//!
//! An owner is re-enabled *before* its modal window is destroyed: a platform
//! choosing what to activate next skips a disabled window, so destroying the
//! modal first can hand the activation to another application. Every close the
//! front layer makes therefore goes through [`close_window`].

use std::cell::RefCell;
use std::rc::Rc;

use crate::backend::{Backend, WindowId};

thread_local! {
    /// Every modal window whose owner it still holds disabled.
    static MODALS: RefCell<Vec<Modal>> = const { RefCell::new(Vec::new()) };
}

struct Modal {
    backend: Rc<dyn Backend>,
    window: WindowId,
    owner: WindowId,
}

impl Modal {
    fn on(&self, backend: &Rc<dyn Backend>) -> bool {
        std::ptr::addr_eq(Rc::as_ptr(&self.backend), Rc::as_ptr(backend))
    }
}

/// Holds an owner disabled for its modal window. Dropping it releases the
/// owner, so an error or a panic on the way cannot leave it disabled.
pub(crate) struct Hold {
    backend: Rc<dyn Backend>,
    window: WindowId,
}

impl Hold {
    /// Disables `owner` until `window`, its modal window, closes.
    pub(crate) fn new(backend: &Rc<dyn Backend>, window: WindowId, owner: WindowId) -> Hold {
        MODALS.with_borrow_mut(|modals| {
            modals.push(Modal {
                backend: Rc::clone(backend),
                window,
                owner,
            });
        });
        backend.set_window_enabled(owner, false);
        Hold {
            backend: Rc::clone(backend),
            window,
        }
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        release(&self.backend, self.window);
    }
}

/// Re-enables the owner of `window`, unless another modal window of the same
/// owner is still open. A no-op for a window that is not holding one.
fn release(backend: &Rc<dyn Backend>, window: WindowId) {
    let freed = MODALS
        .try_with(|modals| {
            let mut modals = modals.borrow_mut();
            let at = modals
                .iter()
                .position(|m| m.window == window && m.on(backend))?;
            let gone = modals.remove(at);
            let still = modals
                .iter()
                .any(|m| m.owner == gone.owner && m.on(backend));
            (!still).then_some(gone.owner)
        })
        .ok()
        .flatten();
    if let Some(owner) = freed {
        backend.set_window_enabled(owner, true);
    }
}

/// Closes `window`, giving its owner back first if it is modal.
pub(crate) fn close_window(backend: &Rc<dyn Backend>, window: WindowId) {
    release(backend, window);
    backend.close_window(window);
}
