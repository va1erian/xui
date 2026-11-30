//! Multi-selection gestures: the rubber band, Ctrl+A and the press inside a
//! multi-selection that waits for the release.
//!
//! At the standard bounds a large tile is 210 x 66 px with a 4 px gap, so the
//! view has two columns: tile `n` sits at column `n % 2`, row `n / 2`, and
//! everything right of x = 424 is empty space.

use super::*;
use crate::backend::headless::DrawOp;
use crate::backend::{Rgba, TimerId};

fn move_to(x: i32, y: i32) -> Event {
    Event::MouseMove {
        x,
        y,
        modifiers: Modifiers::NONE,
    }
}

fn release(x: i32, y: i32) -> Event {
    Event::MouseUp {
        x,
        y,
        button: MouseButton::Left,
        modifiers: Modifiers::NONE,
    }
}

fn multi(ui: &Ui<u32>, count: usize, height: i32) -> IconView<u32> {
    let items: Vec<String> = (0..count).map(|index| format!("item {index}")).collect();
    IconView::with_model(ui, Rect::new(0, 0, WIDTH, height), items)
        .unwrap()
        .multi_select(true)
}

/// Reports each selection change as the size of the set.
fn reporting(view: IconView<u32>) -> IconView<u32> {
    view.on_selection(|items| Some(items.len() as u32))
}

#[test]
fn a_rubber_band_selects_exactly_the_tiles_it_touches() {
    let (backend, core, ui) = setup();
    let log = log();
    let items = reporting(multi(&ui, 6, HEIGHT));
    let runtime = Runtime::primary(core, TestApp(Rc::clone(&log)));

    runtime.deliver(items.id(), &left(500, 10));
    assert!(items.selection().is_empty(), "the press cleared item 0");
    assert_eq!(
        backend.captured(),
        Some(items.id()),
        "the band holds the pointer"
    );
    runtime.deliver(items.id(), &move_to(502, 11));
    assert!(items.selection().is_empty(), "inside the drag distance");

    // From empty space across the right column's first two rows.
    runtime.deliver(items.id(), &move_to(300, 100));
    assert_eq!(items.selection(), vec![1, 3]);
    runtime.deliver(items.id(), &move_to(300, 50));
    assert_eq!(items.selection(), vec![1], "shrinking drops item 3 live");
    runtime.deliver(items.id(), &release(300, 50));
    assert_eq!(items.selection(), vec![1]);
    assert_eq!(backend.captured(), None);
    assert!(
        backend.live_timers().is_empty(),
        "the auto-scroll timer stopped"
    );
    runtime.deliver(WidgetId::NONE, &Event::Wake);
    assert_eq!(*log.borrow(), vec![0, 2, 1], "one message per change");
}

#[test]
fn ctrl_toggles_the_band_against_the_existing_selection() {
    let (_backend, core, ui) = setup();
    let items = multi(&ui, 6, HEIGHT);
    let runtime = Runtime::primary(core, TestApp(log()));
    items.set_selection(&[0, 1]);

    runtime.deliver(items.id(), &left_mod(500, 10, ctrl()));
    assert_eq!(items.selection(), vec![0, 1], "Ctrl keeps the selection");
    runtime.deliver(items.id(), &move_to(300, 100));
    assert_eq!(items.selection(), vec![0, 3], "item 1 toggles out, 3 in");
}

#[test]
fn the_band_scrolls_the_view_and_keeps_selecting() {
    let (backend, core, ui) = setup();
    let items = multi(&ui, 40, 100);
    let runtime = Runtime::primary(core, TestApp(log()));

    runtime.deliver(items.id(), &left(500, 10));
    // The move selects up to the pointer but leaves scrolling to the timer.
    runtime.deliver(items.id(), &move_to(300, 150));
    assert_eq!(items.state.borrow().offset, 0);
    assert_eq!(items.selection(), vec![1, 3, 5], "up to content y 150");

    // Each tick 50 px below the viewport scrolls 51 px and keeps selecting.
    let timer: Vec<TimerId> = backend.live_timers();
    assert_eq!(timer.len(), 1);
    let tick = Event::Timer { id: timer[0] };
    runtime.deliver(WidgetId::NONE, &tick);
    assert_eq!(items.state.borrow().offset, 51);
    runtime.deliver(WidgetId::NONE, &tick);
    assert_eq!(items.state.borrow().offset, 102);
    assert!(items.selection().contains(&7), "the fourth row joined");

    // Above the view it scrolls back up a row per tick at most.
    runtime.deliver(items.id(), &move_to(300, -500));
    runtime.deliver(WidgetId::NONE, &tick);
    assert_eq!(items.state.borrow().offset, 32);
    runtime.deliver(items.id(), &release(300, -500));
    assert!(backend.live_timers().is_empty());
}

#[test]
fn without_a_timer_each_move_scrolls_the_band() {
    let (backend, core, ui) = setup();
    backend.set_timers_available(false);
    let items = multi(&ui, 40, 100);
    let runtime = Runtime::primary(core, TestApp(log()));

    runtime.deliver(items.id(), &left(500, 10));
    runtime.deliver(items.id(), &move_to(300, 150));
    assert_eq!(items.state.borrow().offset, 51);
    assert_eq!(items.selection(), vec![1, 3, 5], "up to content y 201");
}

#[test]
fn a_straight_drag_selects_what_it_crosses() {
    let (_backend, core, ui) = setup();
    // Five tiles leave the slot under the right column empty.
    let items = multi(&ui, 5, HEIGHT);
    let runtime = Runtime::primary(core, TestApp(log()));

    runtime.deliver(items.id(), &left(300, 150));
    runtime.deliver(items.id(), &move_to(300, 20));
    assert_eq!(items.selection(), vec![1, 3]);
}

#[test]
fn a_release_on_an_item_the_model_dropped_changes_nothing() {
    let (_backend, core, ui) = setup();
    let items = multi(&ui, 6, HEIGHT);
    let runtime = Runtime::primary(core, TestApp(log()));
    items.set_selection(&[1, 5]);

    let point = center(&items, 5);
    runtime.deliver(items.id(), &left(point.x, point.y));
    items.state.borrow_mut().model = Rc::new(vec!["a".to_string(), "b".to_string()]);
    runtime.deliver(items.id(), &release(point.x, point.y));
    assert_eq!(
        items.selection(),
        vec![1, 5],
        "no collapse to a missing item"
    );
}

#[test]
fn the_band_paints_a_translucent_accent_rectangle() {
    let (backend, core, ui) = setup();
    let items = multi(&ui, 6, HEIGHT);
    let runtime = Runtime::primary(core, TestApp(log()));
    let accent = ui.theme().accent;

    runtime.deliver(items.id(), &left(500, 10));
    runtime.deliver(items.id(), &move_to(300, 100));
    backend.render(items.id());
    let ops = backend.ops(items.id());
    let band = Rect::new(300, 10, 500, 100);
    assert!(ops.iter().any(|op| matches!(
        op,
        DrawOp::FillRgba(rect, Rgba { r, g, b, a })
            if *rect == band && (*r, *g, *b) == (accent.r, accent.g, accent.b) && *a < 255
    )));
    let top_edge = Rect::new(300, 10, 500, 11);
    assert!(
        ops.iter().any(
            |op| matches!(op, DrawOp::Fill(rect, color) if *rect == top_edge && *color == accent)
        ),
        "a crisp accent border"
    );

    runtime.deliver(items.id(), &release(300, 100));
    backend.render(items.id());
    assert!(
        !backend
            .ops(items.id())
            .iter()
            .any(|op| matches!(op, DrawOp::FillRgba(rect, _) if *rect == band)),
        "the band is gone after the release"
    );
}

#[test]
fn single_mode_has_no_band() {
    let (backend, core, ui) = setup();
    let items = view(&ui, 6);
    let runtime = Runtime::primary(core, TestApp(log()));

    runtime.deliver(items.id(), &left(500, 10));
    runtime.deliver(items.id(), &move_to(300, 100));
    assert!(items.selection().is_empty());
    assert_eq!(backend.captured(), None);
}

#[test]
fn a_press_on_empty_space_with_nothing_selected_raises_nothing() {
    let (_backend, core, ui) = setup();
    let log = log();
    let items = reporting(view(&ui, 6));
    let runtime = Runtime::primary(core, TestApp(Rc::clone(&log)));
    items.select(None);

    let empty = empty_point();
    runtime.deliver(items.id(), &left(empty.x, empty.y));
    runtime.deliver(WidgetId::NONE, &Event::Wake);
    assert!(log.borrow().is_empty());
}

#[test]
fn ctrl_a_selects_everything_once_in_multi_mode_only() {
    let (_backend, core, ui) = setup();
    let log = log();
    let items = reporting(multi(&ui, 5, HEIGHT));
    let single = view(&ui, 5);
    let runtime = Runtime::primary(core, TestApp(Rc::clone(&log)));
    let select_all = Event::KeyDown {
        key: Key::A,
        modifiers: ctrl(),
        repeat: 1,
        system: false,
    };

    runtime.deliver(items.id(), &select_all);
    runtime.deliver(items.id(), &select_all);
    assert_eq!(items.selection(), vec![0, 1, 2, 3, 4]);
    runtime.deliver(single.id(), &select_all);
    assert_eq!(single.selection(), vec![0]);
    runtime.deliver(WidgetId::NONE, &Event::Wake);
    assert_eq!(*log.borrow(), vec![5], "a second Ctrl+A changes nothing");

    items.select(Some(2));
    items.select_all();
    assert_eq!(items.selection(), vec![0, 1, 2, 3, 4]);
    assert_eq!(items.focused(), Some(2), "the focus stays");
}

#[test]
fn a_press_inside_a_multi_selection_collapses_on_release() {
    let (backend, core, ui) = setup();
    let log = log();
    let items = reporting(multi(&ui, 6, HEIGHT));
    let runtime = Runtime::primary(core, TestApp(Rc::clone(&log)));
    items.set_selection(&[1, 2, 4]);

    let point = center(&items, 2);
    runtime.deliver(items.id(), &left(point.x, point.y));
    assert_eq!(items.selection(), vec![1, 2, 4], "kept until the release");
    assert_eq!(items.focused(), Some(2));
    assert_eq!(backend.captured(), Some(items.id()));
    runtime.deliver(items.id(), &release(point.x, point.y));
    assert_eq!(items.selection(), vec![2]);
    assert_eq!(backend.captured(), None);
    runtime.deliver(WidgetId::NONE, &Event::Wake);
    assert_eq!(*log.borrow(), vec![1], "only the release changed it");
}

#[test]
fn a_press_and_drag_keeps_the_multi_selection() {
    let (_backend, core, ui) = setup();
    let items = multi(&ui, 6, HEIGHT);
    let runtime = Runtime::primary(core, TestApp(log()));

    for drag in [
        move_to(center(&items, 2).x + 20, center(&items, 2).y),
        Event::CaptureChanged,
    ] {
        items.set_selection(&[1, 2, 4]);
        let point = center(&items, 2);
        runtime.deliver(items.id(), &left(point.x, point.y));
        runtime.deliver(items.id(), &drag);
        runtime.deliver(items.id(), &release(point.x, point.y));
        assert_eq!(items.selection(), vec![1, 2, 4], "after {drag:?}");
    }
}

#[test]
fn a_view_disabled_mid_band_still_lets_go_of_the_pointer() {
    let (backend, core, ui) = setup();
    let items = multi(&ui, 6, HEIGHT);
    let runtime = Runtime::primary(core, TestApp(log()));

    runtime.deliver(items.id(), &left(500, 10));
    runtime.deliver(items.id(), &move_to(300, 100));
    items.set_enabled(false);
    runtime.deliver(items.id(), &release(300, 100));
    assert_eq!(backend.captured(), None);
    assert!(backend.live_timers().is_empty());
    assert!(items.state.borrow().marquee.is_none());
}

#[test]
fn edge_paths_of_the_band_and_select_all_are_inert() {
    let (backend, core, ui) = setup();
    let items = multi(&ui, 6, HEIGHT);
    let single = view(&ui, 6);
    let runtime = Runtime::primary(core, TestApp(log()));

    // A tick before the pointer passes the drag distance changes nothing.
    runtime.deliver(items.id(), &left(500, 10));
    let timer = backend.live_timers()[0];
    runtime.deliver(WidgetId::NONE, &Event::Timer { id: timer });
    assert!(items.selection().is_empty());
    assert_eq!(items.state.borrow().offset, 0);

    // Losing the capture ends the band and its timer, keeping its selection.
    runtime.deliver(items.id(), &move_to(300, 100));
    runtime.deliver(items.id(), &Event::CaptureChanged);
    assert!(items.state.borrow().marquee.is_none());
    assert!(backend.live_timers().is_empty());
    assert_eq!(items.selection(), vec![1, 3]);

    // A single-select view keeps its one item.
    single.select_all();
    assert_eq!(single.selection(), vec![0]);
}
