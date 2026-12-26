#![forbid(unsafe_code)]

//! What the nodes of a window hear when the pointer or the activation leaves
//! it, on a real window that is never shown; run them in the sandbox like every
//! test that creates a window.

use std::cell::RefCell;
use std::rc::Rc;

use windows::Win32::UI::WindowsAndMessaging::WM_ACTIVATE;
use xui_core::Rect;
use xui_core::backend::{
    Backend, Event, NodeKind, NodeSpec, ParentRef, PlatformSpec, WidgetId, WindowId,
};
use xui_core::message::Modifiers;
use xui_core::router::WidgetHost;

use super::D2dBackend;
use super::handler::WM_MOUSELEAVE;
use crate::sys::window::Msg;

/// `WA_CLICKACTIVE`, a `WM_ACTIVATE` by a mouse press.
const CLICK_ACTIVE: usize = 2;

/// Records `(target, event)` in delivery order. `heir` is what a menu or a
/// combo box does: when that popup loses the focus, its owner takes it.
struct Log {
    backend: Rc<D2dBackend>,
    events: RefCell<Vec<(WidgetId, Event)>>,
    heir: RefCell<Option<(WidgetId, WidgetId)>>,
    /// What `deactivating` was at each `Activate`.
    guarded: RefCell<Vec<bool>>,
}

impl WidgetHost for Log {
    fn deliver(&self, target: WidgetId, event: &Event) -> bool {
        self.events.borrow_mut().push((target, *event));
        if matches!(event, Event::Activate { .. }) {
            let guarded = self.backend.shared.deactivating.get();
            self.guarded.borrow_mut().push(guarded);
        }
        let heir = *self.heir.borrow();
        if let Some((popup, owner)) = heir
            && popup == target
            && *event == Event::KillFocus
        {
            self.backend.focus(owner);
        }
        true
    }
}

struct Fixture {
    backend: Rc<D2dBackend>,
    window: WindowId,
    log: Rc<Log>,
    node: WidgetId,
}

fn fixture() -> Fixture {
    let backend = Rc::new(D2dBackend::new());
    backend.init();
    let window = backend.open_window(&PlatformSpec::new("presence")).unwrap();
    let log = Rc::new(Log {
        backend: Rc::clone(&backend),
        events: RefCell::default(),
        heir: RefCell::default(),
        guarded: RefCell::default(),
    });
    backend.set_event_sink(window, Rc::clone(&log) as Rc<dyn WidgetHost>);
    let spec = NodeSpec::new(NodeKind::Custom, Rect::new(0, 0, 50, 50));
    let node = backend.create(ParentRef::Window(window), &spec).unwrap();
    Fixture {
        backend,
        window,
        log,
        node,
    }
}

impl Fixture {
    fn send(&self, id: u32, wparam: usize) {
        let hwnd = self.backend.shared.hwnd_of(self.window).unwrap();
        let msg = Msg {
            id,
            wparam,
            lparam: 0,
        };
        self.backend.shared.handle(self.window, hwnd, msg);
    }

    fn hover(&self) {
        let modifiers = Modifiers::NONE;
        let (x, y) = (10, 10);
        self.backend
            .shared
            .pointer(self.window, Event::MouseMove { x, y, modifiers });
    }

    fn take(&self) -> Vec<(WidgetId, Event)> {
        self.log.events.take()
    }
}

fn activate(active: bool) -> Event {
    Event::Activate {
        active,
        minimized: false,
    }
}

#[test]
fn the_pointer_leaving_the_window_tells_the_hovered_node() {
    let f = fixture();
    f.hover();
    f.take();
    f.send(WM_MOUSELEAVE, 0);
    assert_eq!(f.take(), vec![(f.node, Event::MouseLeave)]);
}

#[test]
fn a_captured_node_is_not_told_that_the_pointer_left() {
    let f = fixture();
    f.hover();
    f.backend.set_capture(f.node);
    f.take();
    f.send(WM_MOUSELEAVE, 0);
    assert!(f.take().is_empty());
    f.backend.release_capture();
}

#[test]
fn activation_goes_to_the_window_and_the_focused_node_which_keeps_the_focus() {
    let f = fixture();
    f.backend.shared.focus_node(f.node);
    f.take();
    for (wparam, active) in [(0, false), (CLICK_ACTIVE, true)] {
        f.send(WM_ACTIVATE, wparam);
        let event = activate(active);
        assert_eq!(f.take(), vec![(WidgetId::NONE, event), (f.node, event)]);
        assert_eq!(f.backend.focus_holder(f.window), Some(f.node));
    }
}

/// Focusing a node from its handler must not take the activation back.
#[test]
fn the_activation_is_guarded_while_the_nodes_hear_that_it_is_lost() {
    let f = fixture();
    f.backend.shared.focus_node(f.node);
    f.send(WM_ACTIVATE, 0);
    assert_eq!(f.log.guarded.take(), [true, true]);
    assert!(!f.backend.shared.deactivating.get());
    f.send(WM_ACTIVATE, CLICK_ACTIVE);
    assert_eq!(f.log.guarded.take(), [false, false]);
}

#[test]
fn without_a_focused_node_only_the_window_is_told() {
    let f = fixture();
    f.send(WM_ACTIVATE, 0);
    assert_eq!(f.take(), vec![(WidgetId::NONE, activate(false))]);
}

#[test]
fn a_popup_is_dismissed_first_and_its_owner_is_told() {
    let f = fixture();
    let spec = NodeSpec::new(NodeKind::Custom, Rect::new(200, 0, 250, 50)).popup();
    let popup = f
        .backend
        .create(ParentRef::Window(f.window), &spec)
        .unwrap();
    let told = (WidgetId::NONE, activate(false));
    f.backend.shared.focus_node(popup);
    f.take();
    f.send(WM_ACTIVATE, 0);
    assert_eq!(f.take(), vec![(popup, Event::KillFocus), told]);

    f.backend.shared.focus_node(popup);
    *f.log.heir.borrow_mut() = Some((popup, f.node));
    f.take();
    f.send(WM_ACTIVATE, 0);
    let events = f.take();
    assert_eq!(events[0], (popup, Event::KillFocus));
    assert_eq!(events[1], (f.node, Event::SetFocus));
    assert_eq!(events[2..], [told, (f.node, activate(false))]);
    assert!(!f.backend.shared.deactivating.get());
}
