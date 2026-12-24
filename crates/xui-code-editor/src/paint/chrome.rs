#![forbid(unsafe_code)]

//! What surrounds the text: the line-number gutter, the caret and the
//! scrollbars.

use xui_core::backend::{Canvas, TextAlign, TextVAlign};
use xui_core::geometry::{Point, Rect};
use xui_core::theme::Theme;
use xui_core::widget::scrollbar::{self, Orientation, Scroll};

use crate::markers::MarkerKind;
use crate::metrics::Viewport;
use crate::state::EditorState;
use crate::theme::EditorTheme;
use crate::view::caret_display_col;

/// Line numbers and breakpoint dots.
pub(super) fn paint_gutter(
    canvas: &mut dyn Canvas,
    state: &EditorState,
    theme: &EditorTheme,
    viewport: &Viewport,
    first_line: usize,
    last_line: usize,
) {
    if !state.options.show_gutter {
        return;
    }
    let gutter = viewport.gutter;
    let metrics = viewport.metrics;
    let pad = 4;
    let mut number_style = state.options.font.style(theme.gutter_text);
    number_style.align = TextAlign::End;
    number_style.valign = TextVAlign::Middle;
    for line in first_line..last_line {
        let y = metrics.y_of_line(viewport.text, line, first_line);
        let row = Rect::new(
            gutter.left + pad,
            y,
            gutter.right - pad,
            y + metrics.line_height,
        );
        canvas.draw_text(&(line + 1).to_string(), row, &number_style);
    }
    for marker in &state.markers {
        if marker.kind != MarkerKind::Breakpoint
            || marker.line < first_line
            || marker.line >= last_line
        {
            continue;
        }
        let center = Point::new(
            gutter.left + pad,
            metrics.y_of_line(viewport.text, marker.line, first_line) + metrics.line_height / 2,
        );
        canvas.fill_ellipse(center, 3.0, 3.0, theme.breakpoint);
    }
}

/// The blinking caret.
pub(super) fn paint_caret(
    canvas: &mut dyn Canvas,
    state: &EditorState,
    theme: &EditorTheme,
    viewport: &Viewport,
    first_line: usize,
    last_line: usize,
) {
    if !state.focused || !state.blink_on {
        return;
    }
    let line = state.buffer.line_of_char(state.view.caret);
    if line < first_line || line >= last_line {
        return;
    }
    let col = caret_display_col(&state.buffer, state.options.tab_width, state.view.caret);
    let x = viewport
        .metrics
        .x_of_col(viewport.text, col, state.view.first_col);
    if x < viewport.text.left || x >= viewport.text.right {
        return;
    }
    let y = viewport.metrics.y_of_line(viewport.text, line, first_line);
    canvas.draw_line(
        Point::new(x, y),
        Point::new(x, y + viewport.metrics.line_height),
        theme.caret,
        1.0,
    );
}

/// The vertical and horizontal scrollbars.
pub(super) fn paint_scrollbars(
    canvas: &mut dyn Canvas,
    state: &EditorState,
    viewport: &Viewport,
    first_line: usize,
    first_col: usize,
    xui_theme: &Theme,
) {
    let metrics = viewport.metrics;
    let line_count = state.buffer.line_count();
    if let Some(track) = viewport.vbar {
        let scroll = Scroll {
            viewport: viewport.text.height(),
            content: line_count as i32 * metrics.line_height,
            offset: first_line as i32 * metrics.line_height,
        };
        scrollbar::paint_state(
            canvas,
            track,
            scroll,
            Orientation::Vertical,
            *xui_theme,
            scrollbar::ThumbState::Normal,
        );
    }
    if let Some(track) = viewport.hbar {
        let scroll = Scroll {
            viewport: viewport.text.width(),
            content: state.buffer.max_line_cols(state.options.tab_width) as i32 * metrics.advance,
            offset: first_col as i32 * metrics.advance,
        };
        scrollbar::paint_state(
            canvas,
            track,
            scroll,
            Orientation::Horizontal,
            *xui_theme,
            scrollbar::ThumbState::Normal,
        );
    }
}
