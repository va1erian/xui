//! Apps embedded in another app's window.

use super::*;
use crate::app::Embedded;
use crate::app::runtime::Host;
use crate::arrange::{Handle, LayoutExt, build, button, column, label};
use crate::message::{Key, Modifiers};
use crate::widget::{Button, TaskDialog};

/// What a guest was sent, and what it does about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GuestMsg {
    Clicked,
    Key,
    Ticked(TimerId),
    Rename,
    Close,
    Ask,
}

struct GuestApp {
    log: Rc<RefCell<Vec<GuestMsg>>>,
    prompt: Option<TaskDialog<GuestMsg>>,
}

impl App for GuestApp {
    type Msg = GuestMsg;

    fn update(&mut self, msg: GuestMsg, ui: &mut Ui<GuestMsg>) {
        self.log.borrow_mut().push(msg);
        match msg {
            GuestMsg::Rename => ui.set_window_title("new name"),
            GuestMsg::Close => ui.close(),
            GuestMsg::Ask => {
                let dialog = TaskDialog::new(ui, "Sure?", "Really.").unwrap();
                dialog.open();
                self.prompt = Some(dialog);
            }
            _ => {}
        }
    }
}

type Guest = Embedded<u32, GuestMsg>;

/// A host window, 640x480, with a guest below a 40 pixel label.
struct Stage {
    backend: Rc<HeadlessBackend>,
    window: WindowId,
    ui: Ui<u32>,
    core: Rc<Core<u32>>,
    host: Rc<Runtime<TestApp>>,
    /// The theme the guest's widgets paint with.
    theme: Rc<Cell<Theme>>,
    guest: Rc<Guest>,
    button: Handle<Button<GuestMsg>>,
    timer: Rc<Cell<TimerId>>,
    /// What the host was sent.
    heard: Rc<RefCell<Vec<u32>>>,
    /// What the guest was sent.
    log: Rc<RefCell<Vec<GuestMsg>>>,
}

const TITLED: u32 = 1;
const CLOSED: u32 = 2;
const HOST_KEY: u32 = 3;
const HOST_TIMER: u32 = 4;

impl Stage {
    fn new() -> Stage {
        let (backend, window, core, ui) = setup();
        let (heard, log) = (Rc::default(), Rc::default());
        let (button_handle, timer) = (Handle::new(), Rc::new(Cell::new(TimerId(0))));
        let slot: Handle<Guest> = Handle::new();
        let theme: Rc<RefCell<Option<Rc<Cell<Theme>>>>> = Rc::default();
        let painted = Rc::clone(&theme);
        let (shown, ticking, seen) = (button_handle.clone(), timer.clone(), Rc::clone(&log));
        let make = move |ui: &mut Ui<GuestMsg>| {
            ui.set_window_title("guest");
            *painted.borrow_mut() = Some(ui.theme_handle());
            let press = button("Press").on_click(GuestMsg::Clicked).bind(&shown);
            ui.root(column().child(press.fixed(30.0))).unwrap();
            ui.on_key(|key, _| (key == Key::S).then_some(GuestMsg::Key));
            ui.on_timer(|timer| Some(GuestMsg::Ticked(timer)));
            ui.on_close(|| Some(GuestMsg::Close));
            ticking.set(ui.set_timer(50));
            GuestApp {
                log: seen,
                prompt: None,
            }
        };
        let embedded = build(move |ui: &Ui<u32>| {
            let guest = ui.embed(make)?;
            assert_eq!(guest.title(), "guest", "set before the host listened");
            Ok(guest.on_title(|_| Some(TITLED)).on_close(|| Some(CLOSED)))
        });
        let top = label("host").fixed(40.0);
        ui.root(column().children((top, embedded.bind(&slot).fill(1))))
            .unwrap();
        ui.on_key(|key, _| matches!(key, Key::S | Key::O).then_some(HOST_KEY));
        ui.on_timer(|_| Some(HOST_TIMER));
        let host = Runtime::primary(Rc::clone(&core), test_app(&heard));
        host.attach(backend.as_ref());
        Stage {
            backend,
            window,
            ui,
            core,
            host,
            theme: theme.take().unwrap(),
            guest: slot.get(),
            button: button_handle,
            timer,
            heard,
            log,
        }
    }

    fn inject(&self, target: WidgetId, event: Event) {
        self.backend.inject(self.window, target, event);
        // The headless backend does not pump; drive the wake it would.
        self.backend
            .inject(self.window, WidgetId::NONE, Event::Wake);
    }

    /// The nodes directly in the guest's widget.
    fn guests_nodes(&self) -> Vec<WidgetId> {
        let parent = Some(self.guest.id());
        let ids = (1..200).map(WidgetId::from_raw);
        ids.filter(|&id| self.backend.parent_of(id) == parent)
            .collect()
    }

    fn key(&self, target: WidgetId, key: Key) {
        self.inject(
            target,
            Event::KeyDown {
                key,
                modifiers: Modifiers::NONE,
                repeat: 1,
                system: false,
            },
        );
    }
}

#[test]
fn a_guest_fills_its_widget_and_hears_its_own_nodes() {
    let stage = Stage::new();
    let area = stage.ui.bounds(stage.guest.id());
    assert_eq!(area, Rect::new(0, 40, 640, 480));
    let button = stage.button.get().id();
    // In the coordinates of the guest's widget.
    assert_eq!(stage.ui.bounds(button), Rect::new(0, 0, 640, 30));
    let press = |event: fn(i32, i32) -> Event| stage.inject(button, event(5, 5));
    press(|x, y| Event::MouseDown {
        x,
        y,
        button: crate::message::MouseButton::Left,
        modifiers: Modifiers::NONE,
    });
    press(|x, y| Event::MouseUp {
        x,
        y,
        button: crate::message::MouseButton::Left,
        modifiers: Modifiers::NONE,
    });
    assert_eq!(*stage.log.borrow(), [GuestMsg::Clicked]);
    assert!(stage.heard.borrow().is_empty());
}

#[test]
fn a_guest_follows_the_size_and_the_theme_of_its_host() {
    let stage = Stage::new();
    let size = Rect::new(0, 0, 300, 200);
    stage.ui.apply_moves(&[(stage.guest.id(), size)]);
    crate::widget::Placeable::placed(stage.guest.as_ref(), &stage.ui, size);
    assert_eq!(stage.ui.bounds(stage.button.get().id()).width(), 300);
    stage.ui.set_theme(Theme::dark());
    assert_eq!(stage.theme.get(), Theme::dark());
}

#[test]
fn a_key_goes_to_the_guest_it_was_typed_in_first() {
    let stage = Stage::new();
    let button = stage.button.get().id();
    stage.key(button, Key::S);
    assert_eq!(*stage.log.borrow(), [GuestMsg::Key]);
    assert!(stage.heard.borrow().is_empty(), "the guest took it");
    stage.key(button, Key::O);
    assert_eq!(*stage.heard.borrow(), [HOST_KEY], "the guest ignored it");
    stage.key(WidgetId::NONE, Key::S);
    assert_eq!(*stage.heard.borrow(), [HOST_KEY, HOST_KEY]);
    assert_eq!(stage.log.borrow().len(), 1);
}

#[test]
fn each_app_hears_its_own_timers() {
    let stage = Stage::new();
    let own = stage.timer.get();
    stage.inject(WidgetId::NONE, Event::Timer { id: own });
    assert_eq!(*stage.log.borrow(), [GuestMsg::Ticked(own)]);
    assert!(stage.heard.borrow().is_empty());
    let other = TimerId(own.0 + 100);
    stage.inject(WidgetId::NONE, Event::Timer { id: other });
    assert_eq!(*stage.heard.borrow(), [HOST_TIMER]);
    assert_eq!(stage.log.borrow().len(), 1);
}

#[test]
fn a_guest_renames_and_closes_its_place_and_not_the_window() {
    let stage = Stage::new();
    stage.guest.send_now(GuestMsg::Rename);
    assert_eq!(stage.guest.title(), "new name", "it ran at once");
    assert_eq!(stage.backend.window_title(stage.window).unwrap(), "test");
    stage.guest.request_close();
    stage.inject(WidgetId::NONE, Event::Wake);
    assert!(!stage.guest.is_open());
    assert_eq!(*stage.heard.borrow(), [TITLED, CLOSED]);
    assert!(stage.backend.window_title(stage.window).is_some());
    assert!(!Host::is_closed(stage.host.as_ref()));
    // It does nothing more.
    let count = stage.log.borrow().len();
    stage.guest.send_now(GuestMsg::Rename);
    assert_eq!(stage.log.borrow().len(), count);
}

#[test]
fn a_dialog_of_a_guest_stays_in_its_widget() {
    let stage = Stage::new();
    let before: Vec<WidgetId> = stage.guests_nodes();
    stage.guest.send_now(GuestMsg::Ask);
    let nodes = stage.guests_nodes();
    assert!(nodes.len() > before.len(), "the dialog is the guest's");
    let area = Rect::from_size(stage.ui.bounds(stage.guest.id()).size());
    for node in nodes {
        let bounds = stage.ui.bounds(node);
        assert!(bounds.right <= area.right && bounds.bottom <= area.bottom);
    }
}

#[test]
fn dropping_a_guest_drops_its_app_and_its_timers() {
    let Stage {
        backend,
        window,
        core,
        host,
        guest,
        button,
        log,
        ..
    } = Stage::new();
    let node = button.get().id();
    drop(button);
    // The host's layout holds the widget.
    core.release_retained();
    drop(guest);
    assert_eq!(Rc::strong_count(&log), 1, "the app is gone");
    assert!(!backend.has_node(node), "and its nodes");
    assert!(backend.live_timers().is_empty(), "and its timers");
    backend.inject(window, node, Event::SetFocus);
    drop(host);
}

#[test]
fn a_key_nobody_in_a_guest_handles_is_left_to_the_platform() {
    let stage = Stage::new();
    let press = |key| Event::KeyDown {
        key,
        modifiers: Modifiers {
            alt: true,
            ..Modifiers::NONE
        },
        repeat: 1,
        system: true,
    };
    let target = stage.button.get().id();
    assert!(!stage.host.deliver(target, &press(Key::SPACE)), "Alt+Space");
    assert!(stage.host.deliver(target, &press(Key::S)), "the guest's");
    assert!(stage.host.deliver(target, &press(Key::O)), "the host's");
}
