#![forbid(unsafe_code)]

//! The clipboard commands, and undo/redo moving the view's caret.

use crate::buffer::Buffer;
use crate::platform::Clipboard;
use crate::view::View;

use super::splice;

/// Copies the selection, or the caret's whole line when nothing is selected.
/// Returns whether anything was copied.
pub fn copy(buffer: &Buffer, view: &View, clipboard: &dyn Clipboard) -> bool {
    let text = match view.selection() {
        Some((start, end)) => buffer.slice(start..end),
        None => {
            let line = buffer.line_of_char(view.caret);
            let (_, end) = line_with_terminator(buffer, line);
            buffer.slice(buffer.line_start(line)..end)
        }
    };
    if text.is_empty() {
        return false;
    }
    clipboard.set_text(&text);
    true
}

/// Cuts the selection, or the caret's whole line, to the clipboard. Returns
/// whether the text changed.
pub fn cut(buffer: &mut Buffer, view: &mut View, clipboard: &dyn Clipboard) -> bool {
    match view.selection() {
        Some((start, end)) => {
            let text = buffer.slice(start..end);
            clipboard.set_text(&text);
            buffer.replace(start..end, "", false);
            view.caret = start;
        }
        None => {
            let line = buffer.line_of_char(view.caret);
            let start = buffer.line_start(line);
            let (_, end) = line_with_terminator(buffer, line);
            if start == end {
                return false;
            }
            let text = buffer.slice(start..end);
            clipboard.set_text(&text);
            buffer.remove(start..end, false);
            view.caret = start.min(buffer.len_chars());
        }
    }
    view.anchor = view.caret;
    view.goal_col = None;
    true
}

/// Pastes the clipboard at the caret, replacing the selection. Returns whether
/// the text changed.
pub fn paste(buffer: &mut Buffer, view: &mut View, clipboard: &dyn Clipboard) -> bool {
    let Some(text) = clipboard.text() else {
        return false;
    };
    if text.is_empty() {
        return false;
    }
    splice(buffer, view, &text, false);
    true
}

/// Undoes the last action. Returns whether the text changed.
pub fn undo(buffer: &mut Buffer, view: &mut View) -> bool {
    let Some(caret) = buffer.undo() else {
        return false;
    };
    view.caret = caret.min(buffer.len_chars());
    view.anchor = view.caret;
    view.goal_col = None;
    true
}

/// Redoes the last undone action. Returns whether the text changed.
pub fn redo(buffer: &mut Buffer, view: &mut View) -> bool {
    let Some(caret) = buffer.redo() else {
        return false;
    };
    view.caret = caret.min(buffer.len_chars());
    view.anchor = view.caret;
    view.goal_col = None;
    true
}

/// The end of `line` including its terminator, when it has one.
fn line_with_terminator(buffer: &Buffer, line: usize) -> (usize, usize) {
    let start = buffer.line_start(line);
    let count = buffer.line_count();
    let end = if line + 1 < count {
        buffer.line_start(line + 1)
    } else {
        buffer.len_chars()
    };
    (start, end)
}
