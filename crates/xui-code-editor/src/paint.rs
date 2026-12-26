#![forbid(unsafe_code)]

//! The editor's painter: a monospace grid.
//!
//! One character cell's advance and one line's height are measured once per
//! paint; every other position is `col * advance`. Only the visible lines are
//! drawn, so a 5,000-line file costs the same as a short one. xui has no
//! caret-from-offset query, so the grid does its own arithmetic.

use xui_core::backend::Canvas;
use xui_core::geometry::Rect;
use xui_core::theme::Theme;

use crate::metrics::{CELL_PROBE, Metrics, Viewport};
use crate::popup;
use crate::state::EditorState;
use crate::theme::EditorTheme;

mod chrome;
mod decorations;
#[cfg(test)]
mod tests;
mod text;

use chrome::{paint_caret, paint_gutter, paint_scrollbars};
use decorations::{
    paint_brackets, paint_link, paint_marker_tints, paint_selection, paint_squiggles,
};
use text::paint_lines;

/// Draws `state` into `canvas`.
///
/// xui's software compositor reports [`Canvas::bounds`] as the node's window
/// rectangle with no translation applied, so the painter moves the origin to
/// the node's corner and clips to it, then works in node-local coordinates, as
/// the mouse events do. On a canvas that honours the contract the bounds already
/// sit at the origin and this is a no-op.
///
/// The frame is stroked outside that clip. A stroke is centred on the edge of
/// its rectangle, so under a clip of the same rectangle it would lose the half
/// that lies outside, and the frame would be a half-weight line (and gone on
/// the side the scrollbar covers).
pub(crate) fn paint(
    canvas: &mut dyn Canvas,
    state: &EditorState,
    theme: &EditorTheme,
    xui_theme: &Theme,
) {
    let origin = canvas.bounds();
    let area = Rect::from_size(origin.size());
    canvas.save();
    canvas.set_translation(origin.left as f32, origin.top as f32);
    canvas.push_clip(area);
    let viewport = paint_local(canvas, state, theme, xui_theme, area);
    canvas.pop_clip();
    paint_frame(canvas, state, theme, xui_theme, area);
    // Last, so the popup overlaps the scrollbars and the border it may reach.
    canvas.push_clip(area);
    popup::paint(canvas, state, theme, &viewport);
    canvas.pop_clip();
    canvas.restore();
}

/// The border, in the focus colour while the editor has the focus, and the
/// accent outline of a form editor's selection.
fn paint_frame(
    canvas: &mut dyn Canvas,
    state: &EditorState,
    theme: &EditorTheme,
    xui_theme: &Theme,
    bounds: Rect,
) {
    let border = if state.focused {
        theme.border_focused
    } else {
        theme.border
    };
    canvas.stroke_rect(bounds, border, 1.0);
    if state.selected {
        canvas.stroke_rect(bounds, xui_theme.accent, 2.0);
    }
}

/// Draws `state` into `bounds`, the node's area at the canvas origin, and
/// returns the viewport it laid out (everything but the frame and the popup).
fn paint_local(
    canvas: &mut dyn Canvas,
    state: &EditorState,
    theme: &EditorTheme,
    xui_theme: &Theme,
    bounds: Rect,
) -> Viewport {
    let dpi = canvas.dpi();
    let style = state.options.font.style(theme.text);
    let measured = canvas.measure_text(CELL_PROBE, &style);
    let line_count = state.buffer.line_count();
    let metrics = Metrics::new(measured, line_count, state.options.show_gutter, dpi);
    let viewport = Viewport::split(
        bounds,
        metrics,
        line_count,
        state.buffer.max_line_cols(state.options.tab_width),
        dpi,
    );
    let first_line = viewport.first_line(state.view.first_line, line_count);
    let last_line = (first_line + viewport.visible_lines).min(line_count);
    let first_col = state.view.first_col;

    canvas.fill_rect(bounds, theme.background);
    if state.options.show_gutter {
        canvas.fill_rect(viewport.gutter, theme.gutter_background);
    }

    paint_current_line(canvas, state, theme, &viewport, first_line, line_count);
    paint_marker_tints(canvas, state, theme, &viewport, first_line, last_line);

    if let Some((start, end)) = state.view.selection() {
        let color = if state.focused {
            theme.selection
        } else {
            theme.selection_unfocused
        };
        paint_selection(
            canvas, state, &viewport, first_line, last_line, start, end, color,
        );
    }

    paint_brackets(canvas, state, theme, &viewport, first_line, last_line);
    paint_lines(canvas, state, theme, &viewport, first_line, last_line);
    paint_squiggles(canvas, state, theme, &viewport, first_line, last_line);
    paint_link(canvas, state, theme, &viewport, first_line);
    paint_gutter(canvas, state, theme, &viewport, first_line, last_line);
    paint_caret(canvas, state, theme, &viewport, first_line, last_line);

    paint_scrollbars(canvas, state, &viewport, first_line, first_col, xui_theme);
    viewport
}

/// The current line's highlight, behind the text.
fn paint_current_line(
    canvas: &mut dyn Canvas,
    state: &EditorState,
    theme: &EditorTheme,
    viewport: &Viewport,
    first_line: usize,
    line_count: usize,
) {
    if !state.focused {
        return;
    }
    let line = state.buffer.line_of_char(state.view.caret);
    if line < first_line || line >= first_line + viewport.visible_lines || line >= line_count {
        return;
    }
    let y = viewport.metrics.y_of_line(viewport.text, line, first_line);
    let row = Rect::new(
        viewport.text.left,
        y,
        viewport.text.right,
        y + viewport.metrics.line_height,
    );
    canvas.fill_rect(row, theme.current_line);
}

/// The intersection of two rectangles, or `None` when they do not overlap.
fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let left = a.left.max(b.left);
    let top = a.top.max(b.top);
    let right = a.right.min(b.right);
    let bottom = a.bottom.min(b.bottom);
    (left < right && top < bottom).then(|| Rect::new(left, top, right, bottom))
}
