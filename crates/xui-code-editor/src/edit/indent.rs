#![forbid(unsafe_code)]

//! Indenting and outdenting the caret line or the selected lines.

use crate::buffer::Buffer;
use crate::options::Options;
use crate::text::advance;
use crate::view::View;

use super::splice;

/// The inclusive line range a selection touches.
fn selected_lines(buffer: &Buffer, view: &View) -> (usize, usize) {
    let (start, end) = view.selection().unwrap_or((view.caret, view.caret));
    let first = buffer.line_of_char(start);
    let mut last = buffer.line_of_char(end);
    // A selection that ends at the very start of a line does not include it.
    if last > first && buffer.line_start(last) == end {
        last -= 1;
    }
    (first, last)
}

/// Indents the selection or the caret.
///
/// With no selection, or one inside a single line, the selection is replaced by
/// spaces up to the next tab stop (counted in display columns, so a `\t`
/// before it advances correctly). A selection spanning lines indents every
/// line it touches by one level and keeps the selection over them. Returns
/// whether the text changed.
pub fn indent(buffer: &mut Buffer, view: &mut View, options: &Options) -> bool {
    let one_line = view
        .selection()
        .is_none_or(|(start, end)| buffer.line_of_char(start) == buffer.line_of_char(end));
    if one_line {
        let start = view.selection().map_or(view.caret, |(start, _)| start);
        let tab = options.tab_width.max(1);
        let line_start = buffer.line_start(buffer.line_of_char(start));
        let column = buffer
            .slice(line_start..start)
            .chars()
            .fold(0, |col, c| advance(col, c, tab));
        splice(buffer, view, &" ".repeat(tab - column % tab), false);
        return true;
    }
    let (first, last) = selected_lines(buffer, view);
    let unit = options.indent();
    let width = unit.chars().count();
    let mut starts: Vec<usize> = (first..=last).map(|line| buffer.line_start(line)).collect();
    starts.sort_unstable();
    buffer.begin_edit();
    for start in starts.into_iter().rev() {
        buffer.insert(start, &unit, false);
        shift(buffer, view, start, width as i64);
    }
    buffer.end_edit();
    view.goal_col = None;
    !unit.is_empty()
}

/// Removes one indent level from every line the selection touches, or from the
/// caret's line. Returns whether the text changed.
pub fn outdent(buffer: &mut Buffer, view: &mut View, options: &Options) -> bool {
    let (first, last) = selected_lines(buffer, view);
    let width = options.tab_width.max(1);
    let mut removals: Vec<(usize, usize)> = Vec::new();
    for line in first..=last {
        let start = buffer.line_start(line);
        let text = buffer.line_string(line);
        let mut count = 0;
        for character in text.chars().take(width) {
            if character == ' ' {
                count += 1;
            } else if character == '\t' {
                count += 1;
                break;
            } else {
                break;
            }
        }
        if count > 0 {
            removals.push((start, count));
        }
    }
    if removals.is_empty() {
        return false;
    }
    buffer.begin_edit();
    for (start, count) in removals.into_iter().rev() {
        buffer.remove(start..start + count, false);
        unshift(buffer, view, start, count);
    }
    buffer.end_edit();
    view.goal_col = None;
    true
}

/// Moves `view`'s caret and anchor by `delta` when they sit after `at`.
fn shift(buffer: &Buffer, view: &mut View, at: usize, delta: i64) {
    let len = buffer.len_chars() as i64;
    let apply = |position: usize| -> usize {
        let position = position as i64;
        if position > at as i64 {
            (position + delta).clamp(0, len) as usize
        } else {
            position as usize
        }
    };
    view.caret = apply(view.caret);
    view.anchor = apply(view.anchor);
}

/// Adjusts `view`'s caret and anchor after `count` chars were removed at `at`:
/// a position after the removed span moves back, one inside it snaps to `at`.
fn unshift(buffer: &Buffer, view: &mut View, at: usize, count: usize) {
    let len = buffer.len_chars();
    let end = at + count;
    let apply = |position: usize| -> usize {
        if position <= at {
            position
        } else if position >= end {
            position - count
        } else {
            at
        }
        .min(len)
    };
    view.caret = apply(view.caret);
    view.anchor = apply(view.anchor);
}
