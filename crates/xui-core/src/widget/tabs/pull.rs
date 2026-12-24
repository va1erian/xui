#![forbid(unsafe_code)]

//! Pulling a tab out of the strip of [`Tabs`]: the host decides what becomes
//! of the page, usually a window of its own.

use std::cell::{Cell, RefCell};

use super::{ChangeMapper, Shared, Tabs};
use crate::app::Ui;
use crate::backend::Cursor;
use crate::units::Dip;

/// How far from the strip a tab must be let go to count as pulled out.
const REACH: Dip = Dip(20.0);

/// A tab held by the pointer.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Held {
    index: usize,
    /// Whether letting go now pulls it out.
    out: bool,
}

/// The drag of a tab, and who wants to know of it.
pub(super) struct Pull<M> {
    on_pull: ChangeMapper<M>,
    held: Cell<Option<Held>>,
}

impl<M: 'static> Pull<M> {
    pub(super) fn new() -> Pull<M> {
        Pull {
            on_pull: RefCell::new(None),
            held: Cell::new(None),
        }
    }

    /// Whether the left button holds a tab.
    pub(super) fn holds(&self) -> bool {
        self.held.get().is_some()
    }

    /// The tab that letting go of now would pull out.
    pub(super) fn leaving(&self) -> Option<usize> {
        self.held.get().filter(|held| held.out).map(|h| h.index)
    }

    /// The left button went down on the tab at `index`.
    pub(super) fn press(&self, ui: &Ui<M>, s: &Shared<M>, index: usize) {
        if self.on_pull.borrow().is_some() {
            self.held.set(Some(Held { index, out: false }));
            ui.set_capture(s.strip_id);
        }
    }

    /// The pointer moved to `y`, in the strip's coordinates.
    pub(super) fn drag(&self, ui: &Ui<M>, s: &Shared<M>, y: i32) {
        let Some(held) = self.held.get() else {
            return;
        };
        let reach = REACH.to_px(ui.dpi()).value();
        let strip = ui.bounds(s.strip_id).height();
        let out = y < -reach || y >= strip + reach;
        if out != held.out {
            self.held.set(Some(Held { out, ..held }));
            let cursor = if out { Cursor::Hand } else { Cursor::Default };
            ui.set_cursor(s.strip_id, cursor);
            ui.invalidate(s.strip_id);
        }
    }

    /// The button came up: the tab pulled out, if one was.
    pub(super) fn release(&self, ui: &Ui<M>, s: &Shared<M>) -> Option<usize> {
        let leaving = self.leaving();
        if self.held.get().is_some() {
            // Forgotten first: giving the capture up reports it lost.
            self.cancel(ui, s);
            ui.release_capture();
        }
        leaving
    }

    /// The drag is over with nothing pulled out.
    pub(super) fn cancel(&self, ui: &Ui<M>, s: &Shared<M>) {
        if self.held.take().is_some() {
            ui.set_cursor(s.strip_id, Cursor::Default);
            ui.invalidate(s.strip_id);
        }
    }

    /// The host's message for the tab at `index` having been pulled out.
    pub(super) fn message(&self, index: usize) -> Option<M> {
        self.on_pull.borrow().as_ref().and_then(|f| f(index))
    }
}

impl<M: 'static> Tabs<M> {
    /// Maps a tab dragged out of the strip to the app's message: the closure
    /// receives its index when it is let go of. The page stays; the app
    /// removes it if it moves it elsewhere.
    pub fn on_pull(self, f: impl Fn(usize) -> Option<M> + 'static) -> Tabs<M> {
        *self.shared.pull.on_pull.borrow_mut() = Some(Box::new(f));
        self
    }
}
