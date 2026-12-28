//! The handle of a canvas element of the page, by which GPU APIs and the app
//! find it: `raw-window-handle` names one by its `data-raw-handle` attribute.

use std::sync::atomic::{AtomicBool, Ordering};

use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawWindowHandle,
    WebWindowHandle, WindowHandle,
};

/// A canvas element that a node owns.
pub(crate) struct PageCanvas {
    id: u32,
    /// Cleared when the node gives the canvas up, which takes it out of the page.
    alive: AtomicBool,
}

impl PageCanvas {
    /// The canvas whose `data-raw-handle` is `id`.
    pub(crate) fn new(id: u32) -> PageCanvas {
        PageCanvas {
            id,
            alive: AtomicBool::new(true),
        }
    }

    /// Says the canvas was given up: its handles are refused from now.
    pub(crate) fn orphan(&self) {
        self.alive.store(false, Ordering::Release);
    }

    fn live(&self) -> Result<(), HandleError> {
        if self.alive.load(Ordering::Acquire) {
            Ok(())
        } else {
            Err(HandleError::Unavailable)
        }
    }
}

impl HasWindowHandle for PageCanvas {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        self.live()?;
        let handle = RawWindowHandle::Web(WebWindowHandle::new(self.id));
        // SAFETY: a web handle is a number to look an element up by, not a pointer:
        // one that names no element any more is not found.
        Ok(unsafe { WindowHandle::borrow_raw(handle) })
    }
}

impl HasDisplayHandle for PageCanvas {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        self.live()?;
        Ok(DisplayHandle::web())
    }
}
