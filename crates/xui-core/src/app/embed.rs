#![forbid(unsafe_code)]

//! Apps inside another app's window: [`Ui::embed`] and the [`Embedded`]
//! widget it returns.
//!
//! A guest is a whole [`App`] with its own `Msg` type and queue, like a
//! secondary window's, but its window is a node of the host's: what its
//! [`Ui`] calls the window is that node. So an app can be written once and
//! shown in a window of its own or in a page of [`Tabs`](crate::widget::Tabs).
//!
//! The backend knows only the host's window, so the host's runtime passes on
//! what concerns the window as a whole and the events of the guest's nodes.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use super::{App, Core, Runtime, Ui};
use crate::backend::{Event, NodeKind, NodeSpec, Result, TimerId, WidgetId};
use crate::geometry::{Rect, Size};
use crate::layout::Constraints;
use crate::message::{Key, Modifiers};
use crate::theme::Theme;
use crate::widget::{Control, Placeable};

/// Told about each new title of a guest.
type TitleHook = Rc<dyn Fn(&str)>;

/// What stands for the window of a guest.
pub(crate) struct Place {
    /// The node of the host the guest lives in.
    node: WidgetId,
    title: RefCell<String>,
    closed: Cell<bool>,
    on_title: RefCell<Option<TitleHook>>,
    on_close: RefCell<Option<Rc<dyn Fn()>>>,
}

impl Place {
    /// The node the guest lives in.
    pub(crate) fn node(&self) -> WidgetId {
        self.node
    }

    /// Whether the guest closed.
    pub(crate) fn is_closed(&self) -> bool {
        self.closed.get()
    }

    pub(crate) fn set_title(&self, title: &str) {
        *self.title.borrow_mut() = title.to_string();
        // Out of the borrow: the hook may replace itself.
        let hook = self.on_title.borrow().clone();
        if let Some(hook) = hook {
            hook(title);
        }
    }

    pub(crate) fn close(&self) {
        if self.closed.replace(true) {
            return;
        }
        let hook = self.on_close.borrow().clone();
        if let Some(hook) = hook {
            hook();
        }
    }
}

/// A guest as the runtime of its host sees it, whatever its app's type.
pub(crate) trait Guest {
    /// Whether `target` is a node of the guest, or of a guest inside it.
    fn owns(&self, target: WidgetId) -> bool;
    /// Whether the guest started `timer`, or a guest inside it.
    fn owns_timer(&self, timer: TimerId) -> bool;
    /// Offers a key typed at `target` to the shortcuts, the innermost app's
    /// first; whether one took it.
    fn claim_key(&self, target: WidgetId, key: Key, modifiers: Modifiers) -> bool;
    /// Hands over an event of the window, or of a node the guest owns; whether
    /// the guest handled it.
    fn pass(&self, target: WidgetId, event: &Event) -> bool;
    /// Follows the host's theme.
    fn follow_theme(&self, theme: Theme);
    /// Stops following the system's theme, as the host chose one.
    fn pin_theme(&self);
    /// Follows the system's theme, unless the guest chose its own.
    fn follow_system_theme(&self, theme: Theme);
    /// Runs the layout passes the last event asked for.
    fn flush(&self);
}

impl<A: App> Guest for Runtime<A> {
    fn owns(&self, target: WidgetId) -> bool {
        self.core().router().knows(target) || self.core().guest_with(target).is_some()
    }

    fn owns_timer(&self, timer: TimerId) -> bool {
        self.core().owns_timer(timer)
    }

    fn claim_key(&self, target: WidgetId, key: Key, modifiers: Modifiers) -> bool {
        self.shortcut(target, key, modifiers)
    }

    fn pass(&self, target: WidgetId, event: &Event) -> bool {
        !self.core().is_closed() && self.dispatch(target, event)
    }

    fn follow_theme(&self, theme: Theme) {
        self.core().adopt_theme(theme);
    }

    fn pin_theme(&self) {
        self.core().pin_theme();
    }

    fn follow_system_theme(&self, theme: Theme) {
        self.core().follow_system_theme(theme);
    }

    fn flush(&self) {
        self.core().flush_layout();
    }
}

impl<M: 'static> Ui<M> {
    /// Builds an app that lives in a widget of this window rather than in a
    /// window of its own.
    ///
    /// `make` gets a [`Ui`] whose window is the widget: its
    /// [`root`](Ui::root) layout fills it, its dialogs and menus stay inside
    /// it, [`set_window_title`](Ui::set_window_title) and
    /// [`close`](Ui::close) reach the host through
    /// [`Embedded::on_title`] and [`Embedded::on_close`], and it follows the
    /// host's theme. A key typed in the guest goes to its own
    /// [`on_key`](Ui::on_key) first and to the host's only if that ignores it.
    ///
    /// Give the widget to a layout to place it. Dropping it drops the app.
    pub fn embed<B, F>(&self, make: F) -> Result<Embedded<M, B::Msg>>
    where
        B: App,
        F: FnOnce(&mut Ui<B::Msg>) -> B,
    {
        let control = Control::new(self, &NodeSpec::new(NodeKind::Container, Rect::default()))?;
        let host = self.core();
        let place = Place {
            node: control.id(),
            title: RefCell::default(),
            closed: Cell::new(false),
            on_title: RefCell::default(),
            on_close: RefCell::default(),
        };
        let core: Rc<Core<B::Msg>> = Core::guest(host, place);
        core.set_icon(host.icon());
        core.theme().set(host.theme().get());
        if host.theme_pinned() {
            core.pin_theme();
        }
        let mut ui = Ui::new(Rc::clone(&core));
        let app = core.building(|| make(&mut ui));
        let runtime = Runtime::new(Rc::clone(&core), app, false);
        let guest: Rc<dyn Guest> = runtime;
        host.add_guest(&guest);
        Ok(Embedded {
            guest,
            core,
            control,
        })
    }
}

/// An app inside a widget, made by [`Ui::embed`]: `M` is the host's message
/// type and `N` the app's own.
pub struct Embedded<M: 'static, N: 'static> {
    /// Declared before the node, so the app's widgets go before it.
    guest: Rc<dyn Guest>,
    core: Rc<Core<N>>,
    control: Control<M>,
}

impl<M: 'static, N: 'static> Embedded<M, N> {
    /// The widget's node.
    pub fn id(&self) -> WidgetId {
        self.control.id()
    }

    /// Sends `msg` to the app's [`update`](App::update), after the event being
    /// handled.
    pub fn send(&self, msg: N) {
        self.core.enqueue(msg);
    }

    /// Runs the app on `msg`, and on what it was sent before, now: the host
    /// can look at what came of it when this returns. An app that is itself
    /// calling the host cannot be entered again; it gets the message later.
    pub fn send_now(&self, msg: N) {
        self.core.enqueue(msg);
        self.guest.pass(WidgetId::NONE, &Event::Wake);
    }

    /// Does what a window's close button does: the app is asked through its
    /// [`on_close`](Ui::on_close), and closes if it has none.
    pub fn request_close(&self) {
        self.guest.pass(WidgetId::NONE, &Event::Close);
    }

    /// Whether the app has not closed itself. A closed app does nothing more;
    /// the host is expected to drop it.
    pub fn is_open(&self) -> bool {
        !self.core.is_closed()
    }

    /// The title the app last gave its window.
    pub fn title(&self) -> String {
        let place = self.core.place();
        place.map_or(String::new(), |place| place.title.borrow().clone())
    }

    /// Maps each new title to the host's message.
    pub fn on_title(self, f: impl Fn(&str) -> Option<M> + 'static) -> Embedded<M, N> {
        let ui = self.control.ui().clone();
        self.set_title_hook(Rc::new(move |title| {
            if let Some(msg) = f(title) {
                ui.emit(msg);
            }
        }));
        self
    }

    fn set_title_hook(&self, hook: TitleHook) {
        if let Some(place) = self.core.place() {
            *place.on_title.borrow_mut() = Some(hook);
        }
    }

    /// Maps the app closing itself to the host's message.
    pub fn on_close(self, f: impl Fn() -> Option<M> + 'static) -> Embedded<M, N> {
        let ui = self.control.ui().clone();
        if let Some(place) = self.core.place() {
            *place.on_close.borrow_mut() = Some(Rc::new(move || {
                if let Some(msg) = f() {
                    ui.emit(msg);
                }
            }));
        }
        self
    }
}

impl<M: 'static, N: 'static> Placeable<M> for Embedded<M, N> {
    fn id(&self) -> WidgetId {
        self.control.id()
    }

    /// An app has no size of its own: it takes what its entry gives it.
    fn measure(&self, _ui: &Ui<M>, _constraints: Constraints) -> Size {
        Size::new(0, 0)
    }

    fn placed(&self, _ui: &Ui<M>, _rect: Rect) {
        self.core.run_layout_hooks();
        self.core.flush_layout();
    }
}

impl<M> Core<M> {
    /// Adds an app that lives in this window; it is forgotten once dropped.
    fn add_guest(&self, guest: &Rc<dyn Guest>) {
        let mut guests = self.guests.borrow_mut();
        guests.retain(|known| known.strong_count() > 0);
        guests.push(Rc::downgrade(guest));
    }

    /// The apps that live in this window, out of the borrow: running one may
    /// add or drop another.
    pub(crate) fn guests(&self) -> Vec<Rc<dyn Guest>> {
        self.guests
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .collect()
    }

    /// The guest `target` belongs to.
    pub(crate) fn guest_with(&self, target: WidgetId) -> Option<Rc<dyn Guest>> {
        self.guests().into_iter().find(|guest| guest.owns(target))
    }

    /// Whether this app or a guest of it started `timer`.
    pub(crate) fn owns_timer(&self, timer: TimerId) -> bool {
        self.timers.borrow().contains(&timer)
            || self.motion().owns_timer(timer)
            || self.guests().iter().any(|guest| guest.owns_timer(timer))
    }

    /// Shows this app and its guests in `theme`.
    pub(crate) fn adopt_theme(&self, theme: Theme) {
        self.theme.set(theme);
        self.invalidate_layout();
        for guest in self.guests() {
            guest.follow_theme(theme);
        }
    }
}
