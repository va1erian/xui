#![forbid(unsafe_code)]

//! Left presses and drags: caret placement, word and line selection, and
//! gutter presses.

use xui_core::app::Ui;
use xui_core::backend::WidgetId;
use xui_core::geometry::Point;

use crate::completing;
use crate::metrics::Viewport;
use crate::state::{EditorState, Effect};
use crate::text::char_col_for_display;
use crate::view::word_range_at;

use super::scrolling::{scrollbar_down, scrollbar_move};
use super::{Outcome, ensure_visible, finish_edit, viewport};

/// Gives a left press to the completion popup when it is open: a click on a
/// candidate accepts it. `None` means the press is the editor's.
pub(super) fn press_popup<M: 'static>(
    state: &mut EditorState,
    ui: &Ui<M>,
    id: WidgetId,
    x: i32,
    y: i32,
) -> Option<Outcome> {
    let outcome = completing::mouse_down(state, ui, id, x, y)?;
    finish_edit(state, ui, id);
    Some(outcome)
}

/// Handles a left-button press: a gutter press, caret placement, word/line
/// selection or a scrollbar drag. `forced_count` overrides the tracked click run
/// when a backend reports a double click as its own event.
pub(super) fn mouse_press<M: 'static>(
    state: &mut EditorState,
    ui: &Ui<M>,
    id: WidgetId,
    x: i32,
    y: i32,
    shift: bool,
    forced_count: Option<u8>,
) -> Outcome {
    state.effects.push(Effect::Focus);
    state.focused = true;
    let layout = viewport(ui, id, state);
    let first_line = layout.first_line(state.view.first_line, state.buffer.line_count());
    // The whole column is the gutter's, including the corner beside the
    // horizontal scrollbar, which would otherwise move the caret.
    if state.gutter_clicks && x < layout.gutter.right {
        let on_gutter = layout.gutter.contains(Point::new(x, y));
        return Outcome {
            gutter_line: on_gutter
                .then(|| line_under(state, &layout, first_line, y))
                .flatten(),
            ..Outcome::default()
        };
    }
    if scrollbar_down(state, ui, &layout, first_line, x, y) {
        return Outcome::default();
    }

    let count = match forced_count {
        Some(count) => {
            state.click.set_count(count, x, y);
            count
        }
        None => state.click.register(x, y),
    };
    state.buffer.break_coalescing();
    let position = position_at(state, &layout, first_line, x, y);
    match count {
        2 => {
            let line = state.buffer.line_of_char(position);
            let column = layout.metrics.col_at(layout.text, x, state.view.first_col);
            let (start, end) = word_range_at(&state.buffer, line, column, state.options.tab_width);
            state.view.anchor = start;
            state.view.caret = end;
            state.view.goal_col = None;
            state.view.dragging = true;
        }
        3 => {
            let line = state.buffer.line_of_char(position);
            let start = state.buffer.line_start(line);
            let end = if line + 1 < state.buffer.line_count() {
                state.buffer.line_start(line + 1)
            } else {
                state.buffer.len_chars()
            };
            state.view.anchor = start;
            state.view.caret = end;
            state.view.goal_col = None;
            state.view.dragging = false;
        }
        _ => {
            state.view.caret = position;
            if !shift {
                state.view.anchor = position;
            }
            state.view.goal_col = None;
            state.view.dragging = true;
        }
    }
    state.captured = true;
    state.effects.push(Effect::Capture);
    state.reset_blink();
    ensure_visible(state, ui, id);
    Outcome::default()
}

/// Handles a mouse move during a text or scrollbar drag.
pub(super) fn mouse_move<M: 'static>(
    state: &mut EditorState,
    ui: &Ui<M>,
    id: WidgetId,
    x: i32,
    y: i32,
) -> Outcome {
    let layout = viewport(ui, id, state);
    let first_line = layout.first_line(state.view.first_line, state.buffer.line_count());
    if scrollbar_move(state, ui, id, &layout, first_line, x, y) {
        return Outcome::default();
    }
    if state.view.dragging {
        state.buffer.break_coalescing();
        let position = position_at(state, &layout, first_line, x, y);
        state.view.caret = position;
        state.view.goal_col = None;
        state.reset_blink();
        ensure_visible(state, ui, id);
    }
    Outcome::default()
}

/// The line drawn at `y`: `None` below the last line of the text, and in the
/// strip under the last whole line that fits, where nothing is drawn.
pub(super) fn line_under(
    state: &EditorState,
    layout: &Viewport,
    first_line: usize,
    y: i32,
) -> Option<usize> {
    let row = (y - layout.text.top) / layout.metrics.line_height;
    let row = usize::try_from(row).ok()?;
    let line = first_line + row;
    (row < layout.visible_lines && line < state.buffer.line_count()).then_some(line)
}

/// The buffer position at a point.
fn position_at(state: &EditorState, layout: &Viewport, first_line: usize, x: i32, y: i32) -> usize {
    let line_count = state.buffer.line_count();
    let line = layout
        .metrics
        .line_at(layout.text, y, first_line, line_count);
    let column = layout.metrics.col_at(layout.text, x, state.view.first_col);
    let text = state.buffer.line_string(line);
    let char_col = char_col_for_display(&text, column, state.options.tab_width);
    state.buffer.line_start(line) + char_col
}
