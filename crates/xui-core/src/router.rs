#![forbid(unsafe_code)]

//! Routes a backend's [`Event`]s to the widget that owns the target node.
//!
//! A backend decodes native input into [`Event`]s and calls
//! [`Router::dispatch`] with the target [`WidgetId`]. Widgets register a
//! handler for their node, which maps the event to the application's `Msg`.
//! This replaces the old per-`HWND` registries: identity is a portable
//! [`WidgetId`], not a platform handle.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use crate::backend::{Event, WidgetId};
use crate::theme::Theme;

mod trail;

use trail::FocusTrail;

/// A handler that consumes a widget's node events, returning whether it did.
type Handler = Rc<dyn Fn(&Event) -> bool>;

/// A listener installed with [`Router::add`], to remove it again.
type Token = usize;

/// Receives events a backend decoded, already targeted at a node.
pub trait WidgetHost {
    /// Delivers `event` to the widget owning `target`, returning whether it was
    /// consumed. Window-level events target [`WidgetId::NONE`].
    ///
    /// The return value lets a host report that it handled the event; event
    /// bubbling to a parent is not implemented yet, so a backend that gets
    /// `false` may, for example, fall through to its platform default.
    fn deliver(&self, target: WidgetId, event: &Event) -> bool;

    /// The system's theme changed while the window was open: `theme` is what
    /// [`Backend::system_theme`](crate::backend::Backend::system_theme) would
    /// answer now. A backend that watches the setting calls this; the host
    /// decides whether its window follows. The default does nothing.
    fn system_theme_changed(&self, theme: Theme) {
        let _ = theme;
    }
}

/// What to run when something happens to a node or to anything nested in it.
#[derive(Default)]
pub(crate) struct Watchers(RefCell<HashMap<u64, Rc<dyn Fn()>>>);

impl Watchers {
    /// Runs `f` whenever `id`, or anything nested in it, is told of.
    pub(crate) fn watch(&self, id: WidgetId, f: impl Fn() + 'static) {
        self.0.borrow_mut().insert(id.raw(), Rc::new(f));
    }

    /// Tells the watchers of `target` and of the nodes it is nested in, which
    /// `parent` leads to.
    pub(crate) fn tell(&self, target: WidgetId, parent: impl Fn(WidgetId) -> Option<WidgetId>) {
        if self.is_empty() {
            return;
        }
        for id in std::iter::successors(Some(target), |id| parent(*id)) {
            let watcher = self.0.borrow().get(&id.raw()).cloned();
            if let Some(watcher) = watcher {
                watcher();
            }
        }
    }

    fn remove(&self, id: WidgetId) {
        self.0.borrow_mut().remove(&id.raw());
    }

    fn is_empty(&self) -> bool {
        self.0.borrow().is_empty()
    }
}

/// The table of node event handlers for one window.
///
/// A node usually has one handler, registered by the widget that owns it, but
/// it may have several: [`Router::add`] appends a listener without disturbing
/// the owner's handler, so a side feature (a tooltip) can observe a widget's
/// events. Every handler for a node runs, in registration order, and the
/// handlers are cloned out before any runs, so a handler may register or drop
/// another widget without fighting the borrow.
#[derive(Default)]
pub struct Router {
    handlers: RefCell<HashMap<u64, Vec<(Token, Handler)>>>,
    presses: Rc<Watchers>,
    creations: Rc<Watchers>,
    trail: Rc<FocusTrail>,
    next_token: Cell<Token>,
}

impl Router {
    /// An empty router.
    pub fn new() -> Router {
        Router::default()
    }

    /// An empty router for an app embedded in the window `host` routes for.
    /// They share their watchers: what happens in the app happens inside the
    /// host's containers too.
    pub(crate) fn inside(host: &Router) -> Router {
        Router {
            presses: Rc::clone(&host.presses),
            creations: Rc::clone(&host.creations),
            trail: Rc::clone(&host.trail),
            ..Router::default()
        }
    }

    /// Allocates a token unique within this router.
    fn token(&self) -> Token {
        let token = self.next_token.get();
        self.next_token.set(token.wrapping_add(1));
        token
    }

    /// Registers the handler for `id`, replacing any previous one.
    pub fn register(&self, id: WidgetId, handler: impl Fn(&Event) -> bool + 'static) {
        let token = self.token();
        self.handlers
            .borrow_mut()
            .insert(id.raw(), vec![(token, Rc::new(handler))]);
    }

    /// Adds `handler` to `id`'s listeners without removing the ones already
    /// there, and returns a token to remove it again with [`Router::remove`].
    pub(crate) fn add(&self, id: WidgetId, handler: impl Fn(&Event) -> bool + 'static) -> Token {
        let token = self.token();
        self.handlers
            .borrow_mut()
            .entry(id.raw())
            .or_default()
            .push((token, Rc::new(handler)));
        token
    }

    /// Removes the listener `token` returned by [`Router::add`], leaving the
    /// node's other handlers untouched.
    pub(crate) fn remove(&self, id: WidgetId, token: Token) {
        let mut handlers = self.handlers.borrow_mut();
        if let Some(listeners) = handlers.get_mut(&id.raw()) {
            listeners.retain(|(existing, _)| *existing != token);
            if listeners.is_empty() {
                handlers.remove(&id.raw());
            }
        }
    }

    /// Removes every handler for `id`, if any.
    pub fn unregister(&self, id: WidgetId) {
        self.handlers.borrow_mut().remove(&id.raw());
        self.presses.remove(id);
        self.creations.remove(id);
        self.trail.forget(id);
    }

    /// Where the keyboard focus has been in this window.
    pub(crate) fn trail(&self) -> &FocusTrail {
        &self.trail
    }

    /// The containers that are told of a press inside them, until they are
    /// unregistered.
    pub(crate) fn presses(&self) -> &Watchers {
        &self.presses
    }

    /// The containers that are told of a node created inside them, until they
    /// are unregistered.
    pub(crate) fn creations(&self) -> &Watchers {
        &self.creations
    }

    /// Offers `event` to every handler for `id`, returning whether any
    /// consumed it. An unregistered target consumes nothing.
    pub fn dispatch(&self, id: WidgetId, event: &Event) -> bool {
        self.trail.observe(id, event);
        let handlers = self.handlers.borrow().get(&id.raw()).cloned();
        match handlers {
            Some(handlers) => handlers
                .iter()
                .fold(false, |used, (_, handler)| handler(event) || used),
            None => false,
        }
    }

    /// Whether `id` has a handler here.
    pub(crate) fn knows(&self, id: WidgetId) -> bool {
        self.handlers.borrow().contains_key(&id.raw())
    }

    /// Whether no handler and no watcher is registered.
    pub fn is_empty(&self) -> bool {
        self.handlers.borrow().is_empty() && self.presses.is_empty() && self.creations.is_empty()
    }
}

impl WidgetHost for Router {
    fn deliver(&self, target: WidgetId, event: &Event) -> bool {
        self.dispatch(target, event)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Event;

    #[test]
    fn a_registered_handler_receives_its_targets_events() {
        let router = Router::new();
        let id = WidgetId::from_raw(7);
        router.register(id, |event| matches!(event, Event::Close));

        assert!(router.dispatch(id, &Event::Close));
        assert!(!router.dispatch(id, &Event::Wake));
    }

    #[test]
    fn an_unregistered_target_consumes_nothing() {
        let router = Router::new();
        assert!(!router.dispatch(WidgetId::from_raw(1), &Event::Close));
    }

    #[test]
    fn an_added_listener_does_not_replace_the_registered_handler() {
        let router = Router::new();
        let id = WidgetId::from_raw(4);
        let seen = Rc::new(Cell::new(0));
        let owner = Rc::clone(&seen);
        let listener = Rc::clone(&seen);
        router.register(id, move |_| {
            owner.set(owner.get() + 1);
            true
        });
        let token = router.add(id, move |_| {
            listener.set(listener.get() + 10);
            false
        });

        assert!(router.dispatch(id, &Event::Close));
        assert_eq!(seen.get(), 11, "both handlers ran");

        router.remove(id, token);
        assert!(router.dispatch(id, &Event::Close));
        assert_eq!(seen.get(), 12, "removing the listener kept the owner");
    }

    #[test]
    fn unregistering_removes_the_handler() {
        let router = Router::new();
        let id = WidgetId::from_raw(3);
        router.register(id, |_| true);
        assert!(!router.is_empty());

        router.unregister(id);
        assert!(router.is_empty());
        assert!(!router.dispatch(id, &Event::Close));
    }

    #[test]
    fn a_press_is_told_to_the_watchers_of_every_ancestor_until_unregistered() {
        let router = Router::new();
        let [root, middle, leaf] = [1, 2, 3].map(WidgetId::from_raw);
        let parent = |id: WidgetId| match id.raw() {
            3 => Some(middle),
            2 => Some(root),
            _ => None,
        };
        let told = Rc::new(RefCell::new(Vec::new()));
        for (name, id) in [("root", root), ("middle", middle)] {
            let told = Rc::clone(&told);
            router
                .presses()
                .watch(id, move || told.borrow_mut().push(name));
        }

        router.presses().tell(leaf, parent);
        assert_eq!(*told.borrow(), ["middle", "root"]);

        told.borrow_mut().clear();
        router.unregister(middle);
        router.presses().tell(leaf, parent);
        assert_eq!(*told.borrow(), ["root"]);
    }

    #[test]
    fn a_handler_may_unregister_itself_during_dispatch() {
        let router = Rc::new(Router::new());
        let id = WidgetId::from_raw(9);
        let weak = Rc::downgrade(&router);
        router.register(id, move |_| {
            if let Some(router) = weak.upgrade() {
                router.unregister(id);
            }
            true
        });

        assert!(router.dispatch(id, &Event::Close));
        assert!(router.is_empty());
    }

    #[test]
    fn the_host_trait_forwards_to_dispatch() {
        use std::cell::Cell;

        let router = Router::new();
        let id = WidgetId::from_raw(5);
        let seen = Rc::new(Cell::new(0));
        let counter = Rc::clone(&seen);
        router.register(id, move |event| {
            counter.set(counter.get() + 1);
            event.is_input()
        });

        assert!(router.deliver(id, &Event::Char('x')));
        assert!(!router.deliver(id, &Event::Wake));
        assert_eq!(seen.get(), 2, "the handler ran for both events");
    }
}
