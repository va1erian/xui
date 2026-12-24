#![forbid(unsafe_code)]

//! Wheel scrolling: notches, remainders and clamping.

use super::super::scrolling::max_first_col;
use super::super::wheel::{WHEEL_COLS, WHEEL_ROWS, wheel_scroll};
use super::*;

/// A wheel event of `delta` units.
fn wheel(delta: i16, horizontal: bool, shift: bool) -> Event {
    Event::MouseWheel {
        delta,
        horizontal,
        x: 80,
        y: 80,
        modifiers: Modifiers {
            shift,
            ..Modifiers::default()
        },
    }
}

/// A long, wide document that scrolls both ways.
fn tall_state() -> EditorState {
    let line = "x".repeat(200);
    let text = vec![line.as_str(); 200].join("\n");
    state(&text)
}

#[test]
fn one_notch_toward_the_user_scrolls_down_by_the_wheel_rows() {
    with_ui(|ui, id| {
        let mut state = tall_state();
        handle(&mut state, ui, id, &wheel(-120, false, false)).expect("wheel is handled");
        assert_eq!(state.view.first_line, WHEEL_ROWS as usize);
    });
}

#[test]
fn one_notch_away_from_the_user_scrolls_up() {
    with_ui(|ui, id| {
        let mut state = tall_state();
        state.view.first_line = 10;
        handle(&mut state, ui, id, &wheel(120, false, false));
        assert_eq!(state.view.first_line, 10 - WHEEL_ROWS as usize);
    });
}

#[test]
fn two_notches_scroll_twice_as_far() {
    with_ui(|ui, id| {
        let mut state = tall_state();
        handle(&mut state, ui, id, &wheel(-240, false, false));
        assert_eq!(state.view.first_line, 2 * WHEEL_ROWS as usize);
    });
}

#[test]
fn partial_deltas_add_up_to_a_notch() {
    with_ui(|ui, id| {
        let mut state = tall_state();
        for _ in 0..3 {
            handle(&mut state, ui, id, &wheel(-40, false, false));
        }
        assert_eq!(state.view.first_line, WHEEL_ROWS as usize);
        assert_eq!(state.wheel_rows_rest, 0);
    });
}

#[test]
fn tiny_touchpad_deltas_eventually_scroll() {
    with_ui(|ui, id| {
        let mut state = tall_state();
        handle(&mut state, ui, id, &wheel(-10, false, false));
        assert_eq!(state.view.first_line, 0, "a sliver of a line waits");
        for _ in 0..3 {
            handle(&mut state, ui, id, &wheel(-10, false, false));
        }
        assert_eq!(state.view.first_line, 1, "four slivers make a line");
    });
}

#[test]
fn wheel_scrolling_clamps_at_the_top() {
    with_ui(|ui, id| {
        let mut state = tall_state();
        state.view.first_line = 1;
        handle(&mut state, ui, id, &wheel(120, false, false));
        assert_eq!(state.view.first_line, 0);
        assert_eq!(state.wheel_rows_rest, 0);
    });
}

#[test]
fn wheel_scrolling_clamps_at_the_bottom() {
    with_ui(|ui, id| {
        let mut state = tall_state();
        let layout = viewport(ui, id, &state);
        let max = state.buffer.line_count() - layout.visible_lines;
        state.view.first_line = max - 1;
        handle(&mut state, ui, id, &wheel(-120, false, false));
        assert_eq!(state.view.first_line, max);
        handle(&mut state, ui, id, &wheel(-120 * 100, false, false));
        assert_eq!(state.view.first_line, max);
    });
}

#[test]
fn shift_wheel_scrolls_horizontally() {
    with_ui(|ui, id| {
        let mut state = tall_state();
        handle(&mut state, ui, id, &wheel(-120, false, true));
        assert_eq!(state.view.first_col, WHEEL_COLS as usize);
        assert_eq!(state.view.first_line, 0);
        handle(&mut state, ui, id, &wheel(120, false, true));
        assert_eq!(state.view.first_col, 0);
    });
}

#[test]
fn a_horizontal_wheel_scrolls_columns_and_clamps() {
    with_ui(|ui, id| {
        let mut state = tall_state();
        let max = max_first_col(&state, &viewport(ui, id, &state)) as usize;
        handle(&mut state, ui, id, &wheel(-120, true, false));
        assert_eq!(state.view.first_col, WHEEL_COLS as usize);
        handle(&mut state, ui, id, &wheel(-120 * 200, true, false));
        assert_eq!(state.view.first_col, max);
        handle(&mut state, ui, id, &wheel(120 * 200, true, false));
        assert_eq!(state.view.first_col, 0);
    });
}

#[test]
fn wheel_scroll_carries_the_remainder_and_drops_it_at_an_end() {
    let mut rest = 0;
    assert_eq!(wheel_scroll(5, &mut rest, -20, 3, 50), 5);
    assert_eq!(rest, -60);
    assert_eq!(wheel_scroll(5, &mut rest, -20, 3, 50), 6);
    assert_eq!(rest, 0);
    assert_eq!(wheel_scroll(0, &mut rest, 20, 3, 50), 0);
    assert_eq!(rest, 0, "partial travel past the top is dropped");
    assert_eq!(
        wheel_scroll(0, &mut rest, -40, 3, 50),
        1,
        "reversing at the top scrolls at once"
    );
    assert_eq!(wheel_scroll(50, &mut rest, -20, 3, 50), 50);
    assert_eq!(rest, 0, "partial travel past the bottom is dropped");
    assert_eq!(
        wheel_scroll(50, &mut rest, 40, 3, 50),
        49,
        "reversing at the bottom scrolls at once"
    );
    assert_eq!(wheel_scroll(49, &mut rest, -140, 3, 50), 50);
    assert_eq!(rest, 0, "landing exactly on the bottom drops the rest");
}
