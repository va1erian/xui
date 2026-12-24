#![forbid(unsafe_code)]

//! Middle clicks on the tabs of [`Tabs`]: the host decides what they do,
//! usually close the page.

use std::cell::{Cell, RefCell};

use super::{ChangeMapper, Tabs};

/// The middle click in progress, and who wants to know of it.
pub(super) struct Middle<M> {
    on_middle_click: ChangeMapper<M>,
    pressed: Cell<Option<usize>>,
}

impl<M: 'static> Middle<M> {
    pub(super) fn new() -> Middle<M> {
        Middle {
            on_middle_click: RefCell::new(None),
            pressed: Cell::new(None),
        }
    }

    /// The middle button went down, on the tab at `index` if there is one.
    pub(super) fn press(&self, index: Option<usize>) {
        self.pressed.set(index);
    }

    /// The press no longer counts: the pointer left the strip, or the tabs
    /// are not the ones it was on.
    pub(super) fn cancel(&self) {
        self.pressed.set(None);
    }

    /// The button came up over the tab at `index`: the host's message, if the
    /// press was on the same one.
    pub(super) fn release(&self, index: Option<usize>) -> Option<M> {
        let pressed = self.pressed.take()?;
        if index != Some(pressed) {
            return None;
        }
        self.on_middle_click
            .borrow()
            .as_ref()
            .and_then(|f| f(pressed))
    }
}

impl<M: 'static> Tabs<M> {
    /// Maps a click of the middle button on a tab to the app's message: the
    /// closure receives the tab's index, whether it is selected or not. The
    /// selection and the page stay; an app that closes the page removes it.
    pub fn on_middle_click(self, f: impl Fn(usize) -> Option<M> + 'static) -> Tabs<M> {
        *self.shared.middle.on_middle_click.borrow_mut() = Some(Box::new(f));
        self
    }
}
