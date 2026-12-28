#![forbid(unsafe_code)]

//! Who has the pointer to itself. The browser grants, refuses and ends its lock later
//! than it is asked, and may be asked again meanwhile.

use std::cell::Cell;

use xui_core::backend::WidgetId;

/// Who wants the pointer, and what the browser made of it.
#[derive(Default)]
pub(crate) struct Lock {
    /// The node that asked for it and has not given it back.
    wanted: Cell<Option<WidgetId>>,
    /// Whether the browser has locked the pointer.
    held: Cell<bool>,
    /// Whether it was asked to let go and has not yet.
    leaving: Cell<bool>,
}

/// What follows from what the browser said.
#[derive(Debug, PartialEq)]
pub(crate) enum Then {
    Nothing,
    /// Tell this node that it has not got the pointer, though it did not give it back.
    Tell(WidgetId),
    /// Have the browser let go: nobody wants the pointer any more.
    LetGo,
}

impl Lock {
    /// The node that has the pointer to itself.
    pub(crate) fn holder(&self) -> Option<WidgetId> {
        let held = self.held.get() && !self.leaving.get();
        self.wanted.get().filter(|_| held)
    }

    /// The node that wants the pointer, whether it has it or not.
    pub(crate) fn wanted(&self) -> Option<WidgetId> {
        self.wanted.get()
    }

    /// `id` asks for the pointer.
    pub(crate) fn want(&self, id: WidgetId) {
        self.wanted.set(Some(id));
    }

    /// `id` gives the pointer back. One that is not granted yet is let go when it is.
    pub(crate) fn give_back(&self, id: WidgetId) -> Then {
        if self.wanted.get() != Some(id) {
            return Then::Nothing;
        }
        self.wanted.set(None);
        if !self.held.get() {
            return Then::Nothing;
        }
        self.leaving.set(true);
        Then::LetGo
    }

    /// The browser says whether the pointer is locked now.
    pub(crate) fn changed(&self, held: bool) -> Then {
        let asked = self.leaving.replace(false);
        self.held.set(held);
        match (held, self.wanted.get()) {
            (true, None) => {
                self.leaving.set(true);
                Then::LetGo
            }
            (false, Some(_)) if !asked => self.lose(),
            // Wanted again while it was let go, it is about to be granted again.
            _ => Then::Nothing,
        }
    }

    /// The browser does not grant the lock.
    pub(crate) fn refused(&self) -> Then {
        if self.held.get() && !self.leaving.get() {
            return Then::Nothing;
        }
        self.lose()
    }

    fn lose(&self) -> Then {
        self.wanted.take().map_or(Then::Nothing, Then::Tell)
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    const ID: WidgetId = WidgetId::from_raw(7);

    #[test]
    fn it_is_held_from_the_grant_until_it_is_given_back() {
        let lock = Lock::default();
        lock.want(ID);
        assert_eq!((lock.wanted(), lock.holder()), (Some(ID), None));
        assert_eq!(lock.changed(true), Then::Nothing);
        assert_eq!(lock.holder(), Some(ID));
        assert_eq!(lock.give_back(ID), Then::LetGo);
        assert_eq!(lock.holder(), None);
        assert_eq!(lock.changed(false), Then::Nothing);
    }

    #[test]
    fn a_lost_or_refused_one_is_told() {
        let lock = Lock::default();
        lock.want(ID);
        assert_eq!(lock.refused(), Then::Tell(ID));
        lock.want(ID);
        lock.changed(true);
        assert_eq!(lock.changed(false), Then::Tell(ID));
        assert_eq!(lock.holder(), None);
    }

    #[test]
    fn one_given_back_before_the_grant_is_let_go_then() {
        let lock = Lock::default();
        lock.want(ID);
        assert_eq!(lock.give_back(ID), Then::Nothing);
        assert_eq!(lock.changed(true), Then::LetGo);
        assert_eq!(lock.changed(false), Then::Nothing);
    }

    #[test]
    fn it_can_be_asked_for_again_at_once() {
        let again = || {
            let lock = Lock::default();
            lock.want(ID);
            lock.changed(true);
            lock.give_back(ID);
            lock.want(ID);
            lock
        };
        let granted = again();
        assert_eq!(granted.changed(false), Then::Nothing);
        assert_eq!(granted.changed(true), Then::Nothing);
        assert_eq!(granted.holder(), Some(ID));
        // The refusal may come before the end of the first lock.
        let refused = again();
        assert_eq!(refused.refused(), Then::Tell(ID));
        assert_eq!(refused.changed(false), Then::Nothing);
    }
}
