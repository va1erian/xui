//! Selecting rows: single, multi and range modes.

use super::*;

#[test]
fn clicking_a_row_selects_and_raises_a_message() {
    let (_backend, core, ui) = setup();
    let list = ListView::new(&ui, Rect::new(0, 0, 120, 88), &["one", "two", "three"])
        .unwrap()
        .on_select(|index| Some(index as u32));
    let runtime = Runtime::primary(core, TestApp(log()));

    runtime.deliver(list.id(), &down(5, row_y(1)));
    runtime.deliver(WidgetId::NONE, &Event::Wake);

    assert_eq!(list.selected(), Some(1));
}

#[test]
fn a_hit_test_uses_node_local_coordinates() {
    let (_backend, core, ui) = setup();
    let list = ListView::new(&ui, Rect::new(40, 200, 160, 288), &["one", "two", "three"])
        .unwrap()
        .on_select(|index| Some(index as u32));
    let runtime = Runtime::primary(core, TestApp(log()));

    runtime.deliver(list.id(), &down(5, row_y(1)));
    runtime.deliver(WidgetId::NONE, &Event::Wake);

    assert_eq!(list.selected(), Some(1));
}

#[test]
fn down_then_return_activates_a_row() {
    let (_backend, core, ui) = setup();
    let log = log();
    let list = ListView::new(&ui, Rect::new(0, 0, 120, 88), &["one", "two", "three"])
        .unwrap()
        .on_activate(|index| Some(index as u32));
    let runtime = Runtime::primary(core, TestApp(Rc::clone(&log)));

    runtime.deliver(list.id(), &key(Key::DOWN));
    runtime.deliver(list.id(), &key(Key::RETURN));
    runtime.deliver(WidgetId::NONE, &Event::Wake);

    assert_eq!(list.selected(), Some(1));
    assert_eq!(*log.borrow(), vec![1]);
}

#[test]
fn select_is_programmatic_and_raises_nothing() {
    let (_backend, core, ui) = setup();
    let log = log();
    let list = ListView::new(&ui, Rect::new(0, 0, 120, 88), &["one", "two", "three"])
        .unwrap()
        .on_select(|index| Some(index as u32));
    let runtime = Runtime::primary(core, TestApp(Rc::clone(&log)));

    list.select(Some(2));
    runtime.deliver(WidgetId::NONE, &Event::Wake);

    assert_eq!(list.selected(), Some(2));
    assert!(log.borrow().is_empty());
}

#[test]
fn multi_select_toggles_and_shift_extends_from_the_anchor() {
    let (_backend, core, ui) = setup();
    let items = ["a", "b", "c", "d", "e"];
    let list = ListView::new(&ui, Rect::new(0, 0, 200, 200), &items)
        .unwrap()
        .selection_mode(SelectionMode::Multi)
        .on_selection(|rows| Some(rows.len() as u32));
    let runtime = Runtime::primary(core, TestApp(log()));

    runtime.deliver(list.id(), &down(5, row_y(1)));
    assert_eq!(list.selection(), vec![1]);
    runtime.deliver(list.id(), &down_mod(5, row_y(3), ctrl()));
    assert_eq!(list.selection(), vec![1, 3]);
    runtime.deliver(list.id(), &down_mod(5, row_y(1), ctrl()));
    assert_eq!(list.selection(), vec![3]);
    runtime.deliver(list.id(), &down_mod(5, row_y(0), shift()));
    assert_eq!(list.selection(), vec![0, 1]);
    runtime.deliver(WidgetId::NONE, &Event::Wake);
}

#[test]
fn the_range_mode_extends_from_the_anchor() {
    let (_backend, core, ui) = setup();
    let items = ["a", "b", "c", "d", "e"];
    let list = ListView::new(&ui, Rect::new(0, 0, 200, 200), &items)
        .unwrap()
        .selection_mode(SelectionMode::Range)
        .on_selection(|rows| Some(rows.len() as u32));
    let runtime = Runtime::primary(core, TestApp(log()));

    runtime.deliver(list.id(), &down(5, row_y(1)));
    runtime.deliver(list.id(), &down_mod(5, row_y(3), shift()));
    assert_eq!(list.selection(), vec![1, 2, 3]);
    runtime.deliver(WidgetId::NONE, &Event::Wake);
}

#[test]
fn double_clicking_a_row_activates_it_and_empty_space_does_not() {
    let (_backend, core, ui) = setup();
    let log = log();
    let list = ListView::new(&ui, Rect::new(0, 0, 120, 200), &["one", "two"])
        .unwrap()
        .on_activate(|index| Some(index as u32 + 10));
    let runtime = Runtime::primary(core, TestApp(Rc::clone(&log)));
    let double = |y| Event::MouseDoubleClick {
        x: 5,
        y,
        button: MouseButton::Left,
        modifiers: Modifiers::NONE,
    };

    runtime.deliver(list.id(), &double(row_y(1)));
    runtime.deliver(list.id(), &double(row_y(5)));
    runtime.deliver(WidgetId::NONE, &Event::Wake);

    assert_eq!(*log.borrow(), vec![11]);
}

/// A mapper is app code: a file dialog replaces the list's rows from
/// `on_activate`/`on_select`. The list must not still hold its state borrowed.
type Slot = Rc<RefCell<Option<Rc<ListView<u32>>>>>;

fn replace_rows(slot: &Slot) {
    if let Some(list) = slot.borrow().as_ref() {
        list.set_items(&["a", "b", "c"]);
    }
}

#[test]
fn activate_may_replace_the_rows_it_was_raised_from() {
    let (_backend, core, ui) = setup();
    let slot: Slot = Rc::default();
    let again = Rc::clone(&slot);
    let list = Rc::new(
        ListView::new(&ui, Rect::new(0, 0, 120, 88), &["one", "two"])
            .unwrap()
            .on_activate(move |_row| {
                replace_rows(&again);
                None
            }),
    );
    *slot.borrow_mut() = Some(Rc::clone(&list));
    let runtime = Runtime::primary(core, TestApp(log()));

    runtime.deliver(list.id(), &key(Key::DOWN));
    runtime.deliver(list.id(), &key(Key::RETURN));
    runtime.deliver(WidgetId::NONE, &Event::Wake);

    assert_eq!(list.len(), 3);
    *slot.borrow_mut() = None;
}

#[test]
fn select_may_replace_the_rows_it_was_raised_from() {
    let (_backend, core, ui) = setup();
    let slot: Slot = Rc::default();
    let again = Rc::clone(&slot);
    let list = Rc::new(
        ListView::new(&ui, Rect::new(0, 0, 120, 88), &["one", "two"])
            .unwrap()
            .on_select(move |_row| {
                replace_rows(&again);
                None
            }),
    );
    *slot.borrow_mut() = Some(Rc::clone(&list));
    let runtime = Runtime::primary(core, TestApp(log()));

    runtime.deliver(list.id(), &down(5, row_y(1)));
    runtime.deliver(list.id(), &key(Key::DOWN));
    runtime.deliver(WidgetId::NONE, &Event::Wake);

    assert_eq!(list.len(), 3);
    *slot.borrow_mut() = None;
}

#[test]
fn ctrl_a_selects_every_row_in_multi_mode_only() {
    let (_backend, core, ui) = setup();
    let items = ["a", "b", "c"];
    let multi = ListView::new(&ui, Rect::new(0, 0, 200, 200), &items)
        .unwrap()
        .selection_mode(SelectionMode::Multi)
        .on_selection(|rows| Some(rows.len() as u32));
    let single = ListView::new(&ui, Rect::new(0, 0, 200, 200), &items).unwrap();
    let runtime = Runtime::primary(core, TestApp(log()));
    let select_all = Event::KeyDown {
        key: Key::A,
        modifiers: ctrl(),
        repeat: 0,
        system: false,
    };

    runtime.deliver(multi.id(), &select_all);
    assert_eq!(multi.selection(), vec![0, 1, 2]);
    runtime.deliver(single.id(), &select_all);
    assert_eq!(single.selection().len(), 1);
    runtime.deliver(WidgetId::NONE, &Event::Wake);
}

fn up(x: i32, y: i32) -> Event {
    Event::MouseUp {
        x,
        y,
        button: MouseButton::Left,
        modifiers: Modifiers::NONE,
    }
}

fn moved(x: i32, y: i32) -> Event {
    Event::MouseMove {
        x,
        y,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn a_press_inside_a_multi_selection_collapses_only_on_a_clean_release() {
    let (backend, core, ui) = setup();
    let log = log();
    let list = ListView::new(&ui, Rect::new(0, 0, 200, 200), &["a", "b", "c", "d"])
        .unwrap()
        .selection_mode(SelectionMode::Multi)
        .on_selection(|rows| Some(rows.len() as u32));
    let runtime = Runtime::primary(core, TestApp(Rc::clone(&log)));

    list.set_selection(&[0, 2, 3]);
    runtime.deliver(list.id(), &down(5, row_y(2)));
    assert_eq!(list.selection(), vec![0, 2, 3], "kept until the release");
    assert_eq!(list.focused(), Some(2));
    assert_eq!(backend.captured(), Some(list.id()));
    runtime.deliver(list.id(), &up(5, row_y(2)));
    assert_eq!(list.selection(), vec![2]);
    assert_eq!(backend.captured(), None);
    runtime.deliver(WidgetId::NONE, &Event::Wake);
    assert_eq!(*log.borrow(), vec![1], "only the release raised a message");

    // A drag past the drag distance, or a lost capture, keeps the set.
    for drag in [moved(5, row_y(2) + 20), Event::CaptureChanged] {
        list.set_selection(&[0, 2, 3]);
        runtime.deliver(list.id(), &down(5, row_y(2)));
        runtime.deliver(list.id(), &drag);
        runtime.deliver(list.id(), &up(5, row_y(2)));
        assert_eq!(list.selection(), vec![0, 2, 3], "after {drag:?}");
    }
}

#[test]
fn select_all_selects_every_row_outside_single_mode() {
    let (_backend, _core, ui) = setup();
    let items = ["a", "b", "c"];
    let multi = ListView::new(&ui, Rect::new(0, 0, 200, 200), &items)
        .unwrap()
        .selection_mode(SelectionMode::Range);
    let single = ListView::new(&ui, Rect::new(0, 0, 200, 200), &items).unwrap();

    multi.select(Some(1));
    multi.select_all();
    assert_eq!(multi.selection(), vec![0, 1, 2]);
    assert_eq!(multi.focused(), Some(1));
    single.select_all();
    assert_eq!(single.selection(), vec![0]);
}

#[test]
fn a_list_disabled_mid_press_still_lets_go_of_the_pointer() {
    let (backend, core, ui) = setup();
    let list = ListView::new(&ui, Rect::new(0, 0, 200, 200), &["a", "b", "c"])
        .unwrap()
        .selection_mode(SelectionMode::Multi);
    let runtime = Runtime::primary(core, TestApp(log()));

    list.set_selection(&[0, 1]);
    runtime.deliver(list.id(), &down(5, row_y(1)));
    assert_eq!(backend.captured(), Some(list.id()));
    list.set_enabled(false);
    runtime.deliver(list.id(), &up(5, row_y(1)));
    assert_eq!(backend.captured(), None);
    assert_eq!(
        list.selection(),
        vec![0, 1],
        "a disabled list does not collapse"
    );
}

#[test]
fn a_deferred_press_still_reports_the_focused_row_to_on_select() {
    let (_backend, core, ui) = setup();
    let log = log();
    let list = ListView::new(&ui, Rect::new(0, 0, 200, 200), &["a", "b", "c"])
        .unwrap()
        .selection_mode(SelectionMode::Multi)
        .on_select(|row| Some(row as u32));
    let runtime = Runtime::primary(core, TestApp(Rc::clone(&log)));

    list.set_selection(&[0, 2]);
    runtime.deliver(list.id(), &down(5, row_y(2)));
    runtime.deliver(WidgetId::NONE, &Event::Wake);
    assert_eq!(list.selection(), vec![0, 2]);
    assert_eq!(*log.borrow(), vec![2]);
}
