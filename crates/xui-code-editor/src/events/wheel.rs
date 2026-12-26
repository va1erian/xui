#![forbid(unsafe_code)]

//! The mouse wheel: notches, carried remainders and clamping.

use xui_core::app::Ui;
use xui_core::backend::WidgetId;

use crate::state::EditorState;

use super::scrolling::max_first_col;
use super::{Outcome, viewport};

/// Rows a wheel notch scrolls.
pub(super) const WHEEL_ROWS: i32 = 3;
/// Columns a horizontal wheel notch scrolls.
pub(super) const WHEEL_COLS: i32 = 3;
/// The wheel delta of one notch. Both backends report `WHEEL_DELTA` units:
/// Win32 passes them through and the canvas backend scales winit's line
/// deltas by it (and passes a touchpad's pixel deltas as-is).
const WHEEL_NOTCH: i32 = 120;

/// Handles a wheel event, vertically or horizontally.
pub(super) fn wheel<M: 'static>(
    state: &mut EditorState,
    ui: &Ui<M>,
    id: WidgetId,
    delta: i16,
    horizontal: bool,
    shift: bool,
) -> Outcome {
    let layout = viewport(ui, id, state);
    if horizontal || shift {
        let max = max_first_col(state, &layout).max(0) as usize;
        state.view.first_col = wheel_scroll(
            state.view.first_col,
            &mut state.wheel_cols_rest,
            delta,
            WHEEL_COLS,
            max,
        );
    } else {
        let line_count = state.buffer.line_count();
        let max = layout.max_first_line(line_count);
        state.view.first_line = wheel_scroll(
            layout.first_line(state.view.first_line, line_count),
            &mut state.wheel_rows_rest,
            delta,
            WHEEL_ROWS,
            max,
        );
        state.view.goal_col = None;
    }
    Outcome::default()
}

/// The first visible line (or column) after a wheel `delta`: `per_notch`
/// steps per [`WHEEL_NOTCH`], proportionally for partial (touchpad) deltas,
/// clamped to `0..=max`.
///
/// Travel short of a whole step is kept in `rest` and added to the next
/// event, so a run of small deltas scrolls instead of rounding to nothing. A
/// positive delta is "away from the user", which shows earlier lines, so it
/// scrolls up.
pub(super) fn wheel_scroll(
    first: usize,
    rest: &mut i32,
    delta: i16,
    per_notch: i32,
    max: usize,
) -> usize {
    let units = *rest + i32::from(delta) * per_notch;
    *rest = units % WHEEL_NOTCH;
    let target = first as i64 - i64::from(units / WHEEL_NOTCH);
    let clamped = target.clamp(0, max as i64);
    // At an end, leftover travel pointing past it is dropped, so reversing
    // direction scrolls at once instead of first unwinding that travel.
    let outward = (clamped == 0 && *rest > 0) || (clamped == max as i64 && *rest < 0);
    if clamped != target || outward {
        *rest = 0;
    }
    clamped as usize
}
