use super::*;

const MIDDLE: MouseButton = MouseButton::Middle;

fn down(x: i32) -> Event {
    Event::MouseDown {
        x,
        y: 8,
        button: MIDDLE,
        modifiers: Modifiers::NONE,
    }
}

fn double(x: i32) -> Event {
    Event::MouseDoubleClick {
        x,
        y: 8,
        button: MIDDLE,
        modifiers: Modifiers::NONE,
    }
}

fn up(x: i32) -> Event {
    Event::MouseUp {
        x,
        y: 8,
        button: MIDDLE,
        modifiers: Modifiers::NONE,
    }
}

/// What two tabs report for `events` on their strip: a selection sends the
/// index, a middle click 100 and the index.
fn reported(events: &[Event]) -> Vec<usize> {
    let (backend, core, ui) = setup();
    let tabs = Tabs::new(&ui, Rect::new(0, 0, 200, 120))
        .unwrap()
        .page("One", &[])
        .page("Two", &[])
        .on_change(Some)
        .on_middle_click(|index| Some(100 + index));
    let log = Rc::new(RefCell::new(Vec::new()));
    let runtime = Runtime::primary(core, TestApp(Rc::clone(&log)));
    runtime.attach(backend.as_ref());
    for event in events {
        backend.inject(ui.window(), tabs.shared.strip_id, *event);
    }
    runtime.drain();
    assert_eq!(tabs.selected(), 0, "a middle click selects nothing");
    assert_eq!(tabs.page_count(), 2, "the page is the app's to remove");
    log.take()
}

#[test]
fn a_middle_click_reports_the_tab_under_it() {
    assert_eq!(reported(&[down(60), up(62)]), [101]);
    // The second of two quick clicks arrives as a double click.
    let twice = [down(10), up(10), double(10), up(10)];
    assert_eq!(reported(&twice), [100, 100]);
}

#[test]
fn a_middle_press_that_ends_elsewhere_reports_nothing() {
    assert_eq!(reported(&[down(10), up(60)]), [0; 0], "another tab");
    assert_eq!(reported(&[down(190), up(190)]), [0; 0], "beside the tabs");
    assert_eq!(reported(&[up(10)]), [0; 0], "pressed outside the strip");
    let left = [down(10), Event::MouseLeave, up(10)];
    assert_eq!(reported(&left), [0; 0], "left the strip on the way");
}

#[test]
fn removing_a_page_forgets_a_middle_press() {
    let (backend, core, ui) = setup();
    let tabs = Tabs::new(&ui, Rect::new(0, 0, 200, 120))
        .unwrap()
        .page("One", &[])
        .page("Two", &[])
        .on_middle_click(Some);
    let log = Rc::new(RefCell::new(Vec::new()));
    let runtime = Runtime::primary(core, TestApp(Rc::clone(&log)));
    runtime.attach(backend.as_ref());
    backend.inject(ui.window(), tabs.shared.strip_id, down(10));
    tabs.remove_page(0);
    backend.inject(ui.window(), tabs.shared.strip_id, up(10));
    runtime.drain();
    assert!(log.borrow().is_empty(), "another page took its place");
}
