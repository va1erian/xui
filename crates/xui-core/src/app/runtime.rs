#![forbid(unsafe_code)]

//! The runtime that owns an app and drains its message queue, the [`Host`]
//! trait the backend's event sink drives, and [`run_app`].

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use super::{App, Core, TimerListener, Ui};
use crate::backend::{Backend, Event, PlatformSpec, Result, WidgetId, WindowId};
use crate::message::{Key, Modifiers};
use crate::router::WidgetHost;
use crate::theme::Theme;

/// The runtime that owns the app and drains the queue into it.
pub(crate) struct Runtime<A: App> {
    core: Rc<Core<A::Msg>>,
    app: RefCell<Option<A>>,
    quits_on_close: bool,
    /// Set once the window this runtime drives has closed, so the sink can drop
    /// the runtime from the secondary-window registry after the event returns.
    closed: Cell<bool>,
}

/// The part of a runtime a backend's event sink needs, erased over the app
/// type so one sink and one registry serve every window.
pub(crate) trait Host {
    /// The window this host drives.
    fn window(&self) -> WindowId;
    /// Offers `event` to the host's app.
    fn deliver(&self, target: WidgetId, event: &Event) -> bool;
    /// Whether the window has closed.
    fn is_closed(&self) -> bool;
    /// Records that the window is closing.
    fn mark_closed(&self);
    /// The system's theme changed to `theme`.
    fn system_theme_changed(&self, theme: Theme);
}

impl<A: App> Runtime<A> {
    /// A runtime for a window whose close quits the loop. The primary window
    /// built by [`run_app`] uses [`Runtime::pending`] instead, so this is only
    /// for the widget unit tests.
    #[cfg(test)]
    pub(crate) fn primary(core: Rc<Core<A::Msg>>, app: A) -> Rc<Runtime<A>> {
        Runtime::new(core, app, true)
    }

    /// Installs this runtime as `backend`'s event sink for its window, as
    /// [`run_app`] does, so a test can deliver window-level events to it.
    #[cfg(test)]
    pub(crate) fn attach(self: &Rc<Runtime<A>>, backend: &dyn Backend) {
        let host: Rc<dyn Host> = Rc::clone(self) as Rc<dyn Host>;
        backend.set_event_sink(self.core.window, Rc::new(Sink::new(Rc::downgrade(&host))));
    }

    /// A runtime over `core`, owning `app`. `quits_on_close` is whether closing
    /// the window also ends the loop (false for a secondary window).
    pub(crate) fn new(core: Rc<Core<A::Msg>>, app: A, quits_on_close: bool) -> Rc<Runtime<A>> {
        Rc::new(Runtime {
            core,
            app: RefCell::new(Some(app)),
            quits_on_close,
            closed: Cell::new(false),
        })
    }

    /// A runtime whose app is built later, once its window is live, so the
    /// widgets lay out at the window's real DPI.
    pub(crate) fn pending(core: Rc<Core<A::Msg>>, quits_on_close: bool) -> Rc<Runtime<A>> {
        Rc::new(Runtime {
            core,
            app: RefCell::new(None),
            quits_on_close,
            closed: Cell::new(false),
        })
    }

    /// Installs the app, drains what was queued before it existed and lays
    /// out what building it changed.
    pub(crate) fn prime(&self, app: A) {
        *self.app.borrow_mut() = Some(app);
        self.drain();
        self.core.flush_layout();
    }

    /// The state behind the window.
    pub(super) fn core(&self) -> &Rc<Core<A::Msg>> {
        &self.core
    }

    /// Offers `event` to the app: shortcuts first, then window-level events,
    /// then the target's widget mapper. Returns whether any of them handled it,
    /// so a backend can keep a claimed key from the platform.
    pub(crate) fn deliver(&self, target: WidgetId, event: &Event) -> bool {
        // Shortcuts are offered to the app before the focused widget, so a menu
        // accelerator (Ctrl+N) works wherever focus sits. The event still goes to
        // the widget, so the mapper must leave the widget's own keys alone.
        let claimed = match event {
            Event::KeyDown { key, modifiers, .. } => self.shortcut(target, *key, *modifiers),
            _ => false,
        };
        self.dispatch(target, event) || claimed
    }

    /// Offers a key typed at `target` to the shortcuts of the embedded app
    /// that has the target, then to this one's; whether one took it.
    pub(super) fn shortcut(&self, target: WidgetId, key: Key, modifiers: Modifiers) -> bool {
        let guest = self.core.guest_with(target);
        if guest.is_some_and(|guest| guest.claim_key(target, key, modifiers)) {
            return true;
        }
        let mapped = self
            .core
            .on_key
            .borrow()
            .as_ref()
            .and_then(|f| f(key, modifiers));
        let Some(msg) = mapped else {
            return false;
        };
        self.core.enqueue(msg);
        // Handled now, not at the next wake: the keys typed after a
        // shortcut may already be queued behind it, and they must
        // see what it did (Ctrl+L clearing an address field before
        // the new address is typed into it).
        self.drain();
        true
    }

    /// Hands `event` to the app, or to the embedded app it is for; one about
    /// the window goes to both.
    pub(super) fn dispatch(&self, target: WidgetId, event: &Event) -> bool {
        if !target.is_none()
            && !self.core.router.knows(target)
            && let Some(guest) = self.core.guest_with(target)
        {
            return guest.pass(target, event);
        }
        if let Event::Timer { id } = event
            && let Some(guest) = self.core.guests().iter().find(|g| g.owns_timer(*id))
        {
            guest.pass(target, event);
            return true;
        }
        let handled = self.dispatch_own(target, event);
        let shared = matches!(
            event,
            Event::Wake | Event::Frame | Event::DisplayChange { .. } | Event::DpiChanged { .. }
        );
        if target.is_none() && shared {
            for guest in self.core.guests() {
                guest.pass(target, event);
            }
        }
        handled
    }

    fn dispatch_own(&self, target: WidgetId, event: &Event) -> bool {
        if target.is_none() {
            match event {
                Event::Wake => {
                    self.core.collect_inbox();
                    self.drain();
                    return true;
                }
                Event::Close => {
                    self.on_close();
                    return true;
                }
                Event::Frame => {
                    self.core.frame();
                    return true;
                }
                // The animation driver's own tick, on a backend with no frame
                // pacing: the app's timer mapping never sees it.
                Event::Timer { id } if self.core.motion().owns_timer(*id) => {
                    self.core.frame();
                    return true;
                }
                Event::Timer { id } => {
                    let mapped = self.core.on_timer.borrow().as_ref().and_then(|f| f(*id));
                    if let Some(msg) = mapped {
                        self.core.enqueue(msg);
                    }
                    // Clone the listeners out first: one may register or remove
                    // another timer listener, and running it under the borrow
                    // would fight the borrow flag.
                    let listeners: Vec<TimerListener<A::Msg>> = self
                        .core
                        .timer_listeners
                        .borrow()
                        .iter()
                        .map(|(_, listener)| Rc::clone(listener))
                        .collect();
                    let listened: Vec<A::Msg> = listeners
                        .iter()
                        .filter_map(|listener| listener(*id))
                        .collect();
                    for msg in listened {
                        self.core.enqueue(msg);
                    }
                    return true;
                }
                Event::DisplayChange { .. } => {
                    let mapped = self
                        .core
                        .on_display_change
                        .borrow()
                        .as_ref()
                        .and_then(|f| f());
                    if let Some(msg) = mapped {
                        self.core.enqueue(msg);
                    }
                    return true;
                }
                Event::DpiChanged { dpi, suggested } => {
                    self.core.run_layout_hooks();
                    let mapped = self
                        .core
                        .on_dpi_changed
                        .borrow()
                        .as_ref()
                        .and_then(|f| f(*dpi, *suggested));
                    if let Some(msg) = mapped {
                        self.core.enqueue(msg);
                    }
                    return true;
                }
                Event::Resize { .. } => self.core.run_layout_hooks(),
                _ => {}
            }
        }
        if !target.is_none()
            && matches!(
                event,
                Event::MouseDown { .. } | Event::MouseDoubleClick { .. }
            )
        {
            let backend = self.core.backend();
            self.core
                .router
                .presses()
                .tell(target, |id| backend.parent(id));
        }
        self.core.router.dispatch(target, event)
    }

    fn on_close(&self) {
        let mapped = self.core.on_close.borrow().as_ref().and_then(|f| f());
        match mapped {
            // The app intercepted the close and keeps the window open.
            Some(msg) => self.core.enqueue(msg),
            None if self.core.place().is_some() => Ui::new(Rc::clone(&self.core)).close(),
            None => {
                self.closed.set(true);
                super::modal::close_window(&self.core.backend, self.core.window);
                if self.quits_on_close {
                    self.core.backend.quit(0);
                }
            }
        }
    }

    /// Drains queued messages into [`App::update`], one at a time, until the
    /// queue is empty or the app is busy. The app is borrowed for the whole of
    /// each `update`, so this cannot re-enter it.
    pub(crate) fn drain(&self) {
        // An embedded app that has closed waits for its host to drop it.
        while !self.core.is_closed() {
            let Some(msg) = self.core.pop() else {
                return;
            };
            let Ok(mut slot) = self.app.try_borrow_mut() else {
                self.core.put_back(msg);
                return;
            };
            let Some(app) = slot.as_mut() else {
                self.core.put_back(msg);
                return;
            };
            let mut ui = Ui::new(Rc::clone(&self.core));
            app.update(msg, &mut ui);
        }
    }
}

impl<A: App> Host for Runtime<A> {
    fn window(&self) -> WindowId {
        self.core.window()
    }

    fn deliver(&self, target: WidgetId, event: &Event) -> bool {
        let handled = Runtime::deliver(self, target, event);
        // One layout pass for whatever the event changed, before the paint
        // the change scheduled.
        self.core.flush_layout();
        for guest in self.core.guests() {
            guest.flush();
        }
        handled
    }

    fn is_closed(&self) -> bool {
        self.closed.get()
    }

    fn mark_closed(&self) {
        self.closed.set(true);
    }

    fn system_theme_changed(&self, theme: Theme) {
        self.core.follow_system_theme(theme);
        self.core.flush_layout();
        for guest in self.core.guests() {
            guest.flush();
        }
    }
}

impl<A: App> Drop for Runtime<A> {
    fn drop(&mut self) {
        // Idempotent: clears this window's registry entry if the runtime is
        // dropped without a close having done it (for example at process exit).
        // An embedded app leaves its host's window alone, but for its timers.
        if self.core.place().is_none() {
            super::secondary::unregister_window(self.core.window());
        } else {
            let ticking = self.core.motion().take_timer();
            for timer in self.core.timers.take().into_iter().chain(ticking) {
                self.core.backend.kill_timer(self.core.window(), timer);
            }
        }
        // The root layout holds a `Ui`, so it would keep this core alive.
        self.core.release_retained();
        // So would an animation whose step holds one.
        self.core.motion().clear();
    }
}

/// The sink a backend drives: a weak handle to a runtime, so the runtime (and
/// its backend) can be dropped without a reference cycle. After every event it
/// drops a window that has closed from the secondary-window registry.
pub(crate) struct Sink {
    host: Weak<dyn Host>,
}

impl Sink {
    /// A sink for `host`, held weakly.
    pub(crate) fn new(host: Weak<dyn Host>) -> Sink {
        Sink { host }
    }
}

impl WidgetHost for Sink {
    fn deliver(&self, target: WidgetId, event: &Event) -> bool {
        let Some(host) = self.host.upgrade() else {
            return false;
        };
        let handled = host.deliver(target, event);
        if host.is_closed() {
            super::secondary::unregister_window(host.window());
        }
        handled
    }

    fn system_theme_changed(&self, theme: Theme) {
        if let Some(host) = self.host.upgrade() {
            host.system_theme_changed(theme);
        }
    }
}

/// Builds a window through `backend`, constructs the app with `make`, and runs
/// the event loop until the window closes or [`Ui::quit`] is called.
///
/// `make` runs via [`Backend::run_with`], once the platform window exists and
/// its DPI is known. A backend that creates its window synchronously builds it
/// before the loop starts; `winit` builds it from inside the loop, after the
/// window is live, so the widgets lay out at the real DPI.
pub fn run_app<A, F>(backend: Rc<dyn Backend>, spec: PlatformSpec, make: F) -> Result<()>
where
    A: App,
    F: FnOnce(&mut Ui<A::Msg>) -> A,
{
    backend.init();
    let window = backend.open_window(&spec)?;
    let core = Core::new(Rc::clone(&backend), window);
    core.set_icon(spec.icon.clone());
    // The runtime exists before the app, so the sink can catch an event that
    // arrives before `make` runs; `drain` puts a message back until `prime`.
    let runtime = Runtime::pending(Rc::clone(&core), true);
    let host: Rc<dyn Host> = Rc::clone(&runtime) as Rc<dyn Host>;
    backend.set_event_sink(window, Rc::new(Sink::new(Rc::downgrade(&host))));

    // The backend calls this once the platform window exists and reports its
    // DPI. It is borrowed rather than boxed so `make` may capture the caller's
    // stack (it is dropped when `run_with` returns).
    let mut make = Some(make);
    let ready_runtime = Rc::clone(&runtime);
    let ready_core = Rc::clone(&core);
    let mut on_ready = || {
        // Called exactly once; a backend that re-fires is a no-op rather than
        // building the app twice.
        let Some(make) = make.take() else {
            return;
        };
        let mut ui = Ui::new(Rc::clone(&ready_core));
        if let Some(theme) = ready_core.backend().system_theme() {
            ready_core.show_theme(theme);
        }
        let app = ready_core.building(|| make(&mut ui));
        ready_runtime.prime(app);
    };

    backend.run_with(window, &mut on_ready);
    if backend.keep_running(Rc::clone(&runtime) as Rc<dyn Any>) {
        return Ok(());
    }
    backend.close_window(window);
    Ok(())
}
