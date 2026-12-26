#![forbid(unsafe_code)]

//! The pointer and the activation leaving a window, through the handler `winit`
//! drives, with no event loop and no OS window.

use std::cell::RefCell;
use std::rc::Rc;

use winit::event::{ElementState, MouseButton};
use xui_core::Rect;
use xui_core::backend::{Backend, NodeKind, NodeSpec, ParentRef, PlatformSpec, WindowId};
use xui_core::router::WidgetHost;

use super::*;
use crate::backend::WinitBackend;

/// Records `(target, event)` in delivery order. `heir` is what a menu
/// or a combo box does: when that popup loses the focus, its owner takes it.
struct Log {
    backend: Rc<WinitBackend>,
    events: RefCell<Vec<(WidgetId, Event)>>,
    heir: RefCell<Option<(WidgetId, WidgetId)>>,
}

impl WidgetHost for Log {
    fn deliver(&self, target: WidgetId, event: &Event) -> bool {
        self.events.borrow_mut().push((target, *event));
        let owner = *self.heir.borrow();
        if let Some((popup, owner)) = owner
            && popup == target
            && *event == Event::KillFocus
        {
            self.backend.focus(owner);
        }
        true
    }
}

struct Fixture {
    app: App<'static>,
    backend: Rc<WinitBackend>,
    log: Rc<Log>,
    window: WindowId,
    a: WidgetId,
    b: WidgetId,
}

/// Two nodes side by side: `a` at x 0..50 and `b` at x 60..110, both 50 high.
fn fixture() -> Fixture {
    let backend = Rc::new(WinitBackend::over(None, None));
    let window = backend.open_window(&PlatformSpec::new("t")).unwrap();
    let log = Rc::new(Log {
        backend: Rc::clone(&backend),
        events: RefCell::default(),
        heir: RefCell::default(),
    });
    backend.set_event_sink(window, Rc::clone(&log) as Rc<dyn WidgetHost>);
    let node = |x: i32| {
        let spec = NodeSpec::new(NodeKind::Custom, Rect::new(x, 0, x + 50, 50));
        backend.create(ParentRef::Window(window), &spec).unwrap()
    };
    let (a, b) = (node(0), node(60));
    Fixture {
        app: App::new(Rc::clone(&backend.shared), None),
        backend,
        log,
        window,
        a,
        b,
    }
}

/// The xui window's OS window, and a native child of it.
const PARENT: u64 = 1;
const CHILD: u64 = 2;

impl Fixture {
    fn enter(&self, os: u64) {
        self.app.pointer_entered(self.window.raw(), os.into());
    }

    fn leave(&self, os: u64) {
        self.app.pointer_left(self.window.raw(), os.into());
    }

    fn move_to(&mut self, x: i32) {
        self.app.cursor_moved(self.window.raw(), f64::from(x), 10.0);
    }

    fn button(&mut self, state: ElementState) {
        self.app
            .mouse_input(self.window.raw(), state, MouseButton::Left);
    }

    fn take(&self) -> Vec<(WidgetId, Event)> {
        self.log.events.take()
    }

    /// The nodes told `MouseLeave` since the last look.
    fn left(&self) -> Vec<WidgetId> {
        self.take()
            .into_iter()
            .filter_map(|(id, event)| (event == Event::MouseLeave).then_some(id))
            .collect()
    }
}

fn activate(active: bool) -> Event {
    Event::Activate {
        active,
        minimized: false,
    }
}

#[test]
fn the_pointer_leaving_the_window_tells_the_hovered_node_once() {
    let mut f = fixture();
    f.enter(PARENT);
    f.move_to(10);
    f.take();
    f.leave(PARENT);
    assert_eq!(f.take(), vec![(f.a, Event::MouseLeave)]);
    f.leave(PARENT);
    assert!(f.take().is_empty());
    // Coming back hovers again.
    f.enter(PARENT);
    f.move_to(10);
    f.leave(PARENT);
    assert_eq!(f.left(), vec![f.a]);
}

#[test]
fn a_leave_without_a_reported_entry_still_counts() {
    let mut f = fixture();
    f.move_to(70);
    f.leave(PARENT);
    assert_eq!(f.left(), vec![f.b]);
}

#[test]
fn a_captured_node_is_not_told_until_the_drag_ends_outside() {
    let mut f = fixture();
    f.enter(PARENT);
    f.move_to(10);
    f.button(ElementState::Pressed);
    f.backend.set_capture(f.a);
    f.take();
    f.leave(PARENT);
    f.move_to(-40);
    assert!(f.left().is_empty(), "the drag goes on");

    // The node ends its drag early: the release still finds it hovered.
    f.backend.release_capture();
    assert!(f.left().is_empty());
    f.button(ElementState::Released);
    assert_eq!(f.left(), vec![f.a]);
}

#[test]
fn a_drag_that_ends_inside_keeps_the_hover() {
    let mut f = fixture();
    f.enter(PARENT);
    f.move_to(10);
    f.button(ElementState::Pressed);
    f.backend.set_capture(f.a);
    f.leave(PARENT);
    f.enter(PARENT);
    f.move_to(20);
    f.backend.release_capture();
    f.button(ElementState::Released);
    assert!(f.left().is_empty());
}

#[test]
fn a_late_leave_does_not_end_the_hover_of_a_native_child() {
    let mut f = fixture();
    f.enter(PARENT);
    f.move_to(10);
    // Onto the child, which reports the pointer before its parent lost it.
    f.enter(CHILD);
    f.move_to(70);
    f.take();
    f.leave(PARENT);
    assert!(f.take().is_empty());
    // And back, in the other order.
    f.leave(CHILD);
    assert_eq!(f.left(), vec![f.b]);
    f.enter(PARENT);
    f.move_to(10);
    f.leave(PARENT);
    assert_eq!(f.left(), vec![f.a]);
}

#[test]
fn activation_goes_to_the_window_and_the_focused_node_which_keeps_the_focus() {
    let f = fixture();
    f.backend.focus(f.a);
    f.take();
    for active in [false, true] {
        f.app.activation_changed(f.window.raw(), active);
        let event = activate(active);
        assert_eq!(f.take(), vec![(WidgetId::NONE, event), (f.a, event)]);
        assert_eq!(f.backend.focus_holder(f.window), Some(f.a));
    }
}

#[test]
fn without_a_focused_node_only_the_window_is_told() {
    let f = fixture();
    f.app.activation_changed(f.window.raw(), false);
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
    f.backend.focus(popup);
    f.take();
    f.app.activation_changed(f.window.raw(), false);
    let told = (WidgetId::NONE, activate(false));
    assert_eq!(f.take(), vec![(popup, Event::KillFocus), told]);

    f.backend.focus(popup);
    *f.log.heir.borrow_mut() = Some((popup, f.a));
    f.take();
    f.app.activation_changed(f.window.raw(), false);
    let events = f.take();
    assert_eq!(events[0], (popup, Event::KillFocus));
    assert_eq!(events[1], (f.a, Event::SetFocus));
    assert_eq!(events[2..], [told, (f.a, activate(false))]);
}
