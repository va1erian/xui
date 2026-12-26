#![forbid(unsafe_code)]

//! `inject` stands in for the pointer or the activation leaving the window.

use super::*;

const LOST: Event = Event::Activate {
    active: false,
    minimized: false,
};

fn mv(x: i32) -> Event {
    Event::MouseMove {
        x,
        y: 10,
        modifiers: Modifiers::NONE,
    }
}

fn up(x: i32) -> Event {
    Event::MouseUp {
        x,
        y: 10,
        button: MouseButton::Left,
        modifiers: Modifiers::NONE,
    }
}

/// A drag from a node that leaves the window and is released at `end`; whether
/// the node was told `MouseLeave` by then, which it is not before the release.
fn told_after_drag_to(end: i32) -> bool {
    let backend = OffscreenBackend::new();
    let window = backend.open_window(&PlatformSpec::new("t")).unwrap();
    let spec = NodeSpec::new(NodeKind::Custom, Rect::new(0, 0, 50, 50));
    let node = backend.create(ParentRef::Window(window), &spec).unwrap();
    let log = Rc::new(RefCell::new(Vec::new()));
    backend.set_event_sink(window, Rc::new(Recorder(Rc::clone(&log))));
    let left = || log.take().contains(&(node, Event::MouseLeave));

    backend.inject(window, mv(10));
    backend.set_capture(node);
    backend.inject(window, Event::MouseLeave);
    backend.inject(window, mv(-40));
    backend.inject(window, mv(end));
    backend.release_capture();
    assert!(!left(), "told before the release");
    backend.inject(window, up(end));
    left()
}

#[test]
fn a_drag_released_outside_ends_the_hover_and_one_released_inside_keeps_it() {
    assert!(told_after_drag_to(-40));
    assert!(!told_after_drag_to(20));
}

#[test]
fn leaving_the_window_tells_the_hovered_node_not_the_focused_one() {
    let backend = OffscreenBackend::new();
    let window = backend.open_window(&PlatformSpec::new("t")).unwrap();
    let node = |x: i32| {
        let spec = NodeSpec::new(NodeKind::Custom, Rect::new(x, 0, x + 50, 50));
        backend.create(ParentRef::Window(window), &spec).unwrap()
    };
    let (hovered, focused) = (node(0), node(60));
    backend.focus(focused);
    let log = Rc::new(RefCell::new(Vec::new()));
    backend.set_event_sink(window, Rc::new(Recorder(Rc::clone(&log))));

    backend.inject(window, mv(10));
    log.take();
    backend.set_capture(hovered);
    assert!(!backend.inject(window, Event::MouseLeave));
    assert!(log.take().is_empty(), "a captured node is not told");

    backend.release_capture();
    log.take();
    assert!(backend.inject(window, Event::MouseLeave));
    assert_eq!(log.take(), vec![(hovered, Event::MouseLeave)]);
    assert!(!backend.inject(window, Event::MouseLeave));
}

#[test]
fn deactivation_goes_to_the_window_then_to_its_focused_node() {
    let backend = OffscreenBackend::new();
    let window = backend.open_window(&PlatformSpec::new("t")).unwrap();
    let other = backend.open_window(&PlatformSpec::new("other")).unwrap();
    let spec = NodeSpec::new(NodeKind::Custom, Rect::new(0, 0, 50, 50));
    let node = backend.create(ParentRef::Window(window), &spec).unwrap();
    backend.focus(node);
    let log = Rc::new(RefCell::new(Vec::new()));
    for id in [window, other] {
        backend.set_event_sink(id, Rc::new(Recorder(Rc::clone(&log))));
    }

    backend.inject(window, LOST);
    assert_eq!(log.take(), vec![(WidgetId::NONE, LOST), (node, LOST)]);
    assert_eq!(backend.focus_holder(window), Some(node));
    // Another window's focus is not this one's business.
    backend.inject(other, LOST);
    assert_eq!(log.take(), vec![(WidgetId::NONE, LOST)]);
}
