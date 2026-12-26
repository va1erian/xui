#![forbid(unsafe_code)]

//! The fills and underlines around the text: marker tints, the selection,
//! bracket highlights and squiggles.

use xui_core::Color;
use xui_core::backend::Canvas;
use xui_core::geometry::{Point, Rect};
use xui_core::units::Dip;

use crate::events::link_range;
use crate::markers::MarkerKind;
use crate::metrics::Viewport;
use crate::state::EditorState;
use crate::text::display_col;
use crate::theme::EditorTheme;

use super::intersect;

/// Faint tints behind lines carrying error or warning markers.
pub(super) fn paint_marker_tints(
    canvas: &mut dyn Canvas,
    state: &EditorState,
    theme: &EditorTheme,
    viewport: &Viewport,
    first_line: usize,
    last_line: usize,
) {
    for marker in &state.markers {
        if marker.line < first_line || marker.line >= last_line {
            continue;
        }
        let color = match marker.kind {
            MarkerKind::Error => theme.error,
            MarkerKind::Warning => theme.warning,
            _ => continue,
        };
        let y = viewport
            .metrics
            .y_of_line(viewport.text, marker.line, first_line);
        let row = Rect::new(
            viewport.gutter.left,
            y,
            viewport.text.right,
            y + viewport.metrics.line_height,
        );
        canvas.fill_rect(row, color.lerp(theme.background, 0.85));
    }
}

/// The selection fill, clipped to the visible text area.
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_selection(
    canvas: &mut dyn Canvas,
    state: &EditorState,
    viewport: &Viewport,
    first_line: usize,
    last_line: usize,
    start: usize,
    end: usize,
    color: Color,
) {
    let text = viewport.text;
    let metrics = viewport.metrics;
    let tab = state.options.tab_width;
    let first_col = state.view.first_col;
    let start_line = state.buffer.line_of_char(start);
    let end_line = state.buffer.line_of_char(end);
    canvas.push_clip(text);
    for line in start_line..=end_line {
        if line < first_line || line >= last_line {
            continue;
        }
        let line_start = state.buffer.line_start(line);
        let line_text = state.buffer.line_string(line);
        let line_len = line_text.chars().count();
        let from = if line == start_line {
            start.saturating_sub(line_start)
        } else {
            0
        };
        let to = if line == end_line {
            end.saturating_sub(line_start)
        } else {
            line_len
        };
        let x0 = metrics.x_of_col(text, display_col(&line_text, from, tab), first_col);
        let mut end_col = display_col(&line_text, to, tab);
        if to == line_len && line < end_line {
            // The newline cell is selected too.
            end_col += 1;
        }
        let mut x1 = metrics.x_of_col(text, end_col, first_col);
        if x1 <= x0 {
            x1 = x0 + metrics.advance;
        }
        let y = metrics.y_of_line(text, line, first_line);
        let cell = Rect::new(x0, y, x1, y + metrics.line_height);
        if let Some(cell) = intersect(cell, text) {
            canvas.fill_rect(cell, color);
        }
    }
    canvas.pop_clip();
}

/// A fill behind the bracket pair at the caret, if any.
pub(super) fn paint_brackets(
    canvas: &mut dyn Canvas,
    state: &EditorState,
    theme: &EditorTheme,
    viewport: &Viewport,
    first_line: usize,
    last_line: usize,
) {
    if !state.focused {
        return;
    }
    let Some((open, close)) = state
        .highlight
        .bracket_pair(&state.buffer, state.view.caret)
    else {
        return;
    };
    for position in [open, close] {
        let line = state.buffer.line_of_char(position);
        if line < first_line || line >= last_line {
            continue;
        }
        let start = state.buffer.line_start(line);
        let text = state.buffer.line_string(line);
        let col = display_col(&text, position - start, state.options.tab_width);
        let x = viewport
            .metrics
            .x_of_col(viewport.text, col, state.view.first_col);
        let y = viewport.metrics.y_of_line(viewport.text, line, first_line);
        let cell = Rect::new(
            x,
            y,
            x + viewport.metrics.advance,
            y + viewport.metrics.line_height,
        );
        if let Some(cell) = intersect(cell, viewport.text) {
            canvas.fill_rect(cell, theme.bracket_match);
        }
    }
}

/// A squiggle under each spanned marker.
pub(super) fn paint_squiggles(
    canvas: &mut dyn Canvas,
    state: &EditorState,
    theme: &EditorTheme,
    viewport: &Viewport,
    first_line: usize,
    last_line: usize,
) {
    let text = viewport.text;
    let metrics = viewport.metrics;
    let tab = state.options.tab_width;
    let first_col = state.view.first_col;
    canvas.push_clip(text);
    for marker in &state.markers {
        if !marker.has_span() || marker.line < first_line || marker.line >= last_line {
            continue;
        }
        let color = match marker.kind {
            MarkerKind::Error => theme.error,
            MarkerKind::Warning => theme.warning,
            _ => theme.gutter_text,
        };
        let line_text = state.buffer.line_string(marker.line);
        let start = display_col(&line_text, marker.start, tab);
        let end = display_col(&line_text, marker.end, tab).max(start + 1);
        let x0 = metrics.x_of_col(text, start, first_col);
        let x1 = metrics.x_of_col(text, end, first_col);
        let y = metrics.y_of_line(text, marker.line, first_line) + metrics.line_height - 2;
        if let Some(span) = intersect(Rect::new(x0, y, x1, y + 2), text) {
            canvas.draw_line(
                Point::new(span.left, span.top),
                Point::new(span.right, span.top),
                color,
                1.0,
            );
        }
    }
    canvas.pop_clip();
}

/// The underline of the symbol a Ctrl+click would report, while Ctrl is held
/// over it.
pub(super) fn paint_link(
    canvas: &mut dyn Canvas,
    state: &EditorState,
    theme: &EditorTheme,
    viewport: &Viewport,
    first_line: usize,
) {
    let dpi = canvas.dpi();
    let Some((start, end)) = link_range(state, viewport, dpi) else {
        return;
    };
    let (text, metrics) = (viewport.text, viewport.metrics);
    let line = state.buffer.line_of_char(start);
    let line_start = state.buffer.line_start(line);
    let line_text = state.buffer.line_string(line);
    let x_of = |position: usize| {
        let col = display_col(&line_text, position - line_start, state.options.tab_width);
        metrics.x_of_col(text, col, state.view.first_col)
    };
    let thickness = Dip(1.0).to_px(dpi).value().max(1);
    let bottom = metrics.y_of_line(text, line, first_line) + metrics.line_height - 1;
    let underline = Rect::new(x_of(start), bottom - thickness, x_of(end), bottom);
    if let Some(underline) = intersect(underline, text) {
        canvas.fill_rect(underline, theme.link);
    }
}
