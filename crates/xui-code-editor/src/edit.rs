#![forbid(unsafe_code)]

//! The editor's edit operations, independent of xui and of the event loop.
//!
//! Each function takes the buffer, the view and (where it needs it) the
//! clipboard, and returns whether the text changed so the widget can raise
//! `on_change`. Keeping the rules here means typing, auto-indent, indentation,
//! cut/copy/paste and undo are all unit-tested directly.

use crate::buffer::Buffer;
use crate::options::Options;
use crate::text::{advance, leading_whitespace};
use crate::view::View;

mod clipboard;
mod indent;
#[cfg(test)]
mod tests;

pub use clipboard::{copy, cut, paste, redo, undo};
pub use indent::{indent, outdent};

/// Replaces the selection (or inserts at the caret) with `text`.
pub(crate) fn splice(buffer: &mut Buffer, view: &mut View, text: &str, coalesce: bool) {
    match view.selection() {
        Some((start, end)) => {
            buffer.replace(start..end, text, coalesce);
            view.caret = start + text.chars().count();
        }
        None => {
            buffer.insert(view.caret, text, coalesce);
            view.caret += text.chars().count();
        }
    }
    view.anchor = view.caret;
    view.goal_col = None;
}

/// The closer that matches an auto-indenting opener.
fn closer_for(opener: char) -> Option<char> {
    match opener {
        '{' => Some('}'),
        '(' => Some(')'),
        '[' => Some(']'),
        _ => None,
    }
}

/// Inserts a typed character, coalescing with the previous typing run.
///
/// With [`Options::smart_indent`], typing a closing bracket (`}`, `)` or `]`)
/// on a line that is only whitespace up to the caret first removes one indent
/// level from that line, as one undo step with the bracket.
pub fn type_char(buffer: &mut Buffer, view: &mut View, options: &Options, character: char) {
    if options.smart_indent
        && matches!(character, '}' | ')' | ']')
        && view.selection().is_none()
        && dedent_before_closer(buffer, view, options, character)
    {
        return;
    }
    splice(buffer, view, &character.to_string(), true);
}

/// Dedents the whitespace-only prefix of the caret's line by one level and
/// inserts `closer` after it. Returns `false` (touching nothing) when the line
/// has no such prefix to dedent.
fn dedent_before_closer(
    buffer: &mut Buffer,
    view: &mut View,
    options: &Options,
    closer: char,
) -> bool {
    let line_start = buffer.line_start(buffer.line_of_char(view.caret));
    let prefix: Vec<char> = buffer.slice(line_start..view.caret).chars().collect();
    if prefix.is_empty() || !prefix.iter().all(|c| *c == ' ' || *c == '\t') {
        return false;
    }
    let tab = options.tab_width.max(1);
    let remove = if prefix.last() == Some(&'\t') {
        1
    } else {
        let column = prefix.iter().fold(0, |col, c| advance(col, *c, tab));
        let spaces = prefix.iter().rev().take_while(|c| **c == ' ').count();
        let step = if column % tab == 0 { tab } else { column % tab };
        step.min(spaces)
    };
    buffer.begin_edit();
    buffer.remove(view.caret - remove..view.caret, false);
    buffer.insert(view.caret - remove, &closer.to_string(), false);
    buffer.end_edit();
    view.caret = view.caret - remove + 1;
    view.anchor = view.caret;
    view.goal_col = None;
    true
}

/// Inserts `text` as a run of typed characters.
#[cfg(test)]
pub fn type_text(buffer: &mut Buffer, view: &mut View, text: &str) {
    splice(buffer, view, text, true);
}

/// Replaces the selection (if any) with a newline that copies the indentation
/// of the line the selection starts on.
pub fn enter(buffer: &mut Buffer, view: &mut View, options: &Options) {
    let selection = view.selection();
    let at = selection.map_or(view.caret, |(start, _)| start);
    let after = selection.map_or(view.caret, |(_, end)| end);
    let line = buffer.line_of_char(at);
    let column = at - buffer.line_start(line);
    let before: String = buffer.line_string(line).chars().take(column).collect();
    let indent = leading_whitespace(&before).to_owned();
    let mut extra = String::new();
    let mut split = false;
    if options.smart_indent {
        let opener = before.trim_end().chars().last();
        if let Some(closer) = opener.and_then(closer_for) {
            extra = if indent.contains('\t') && !indent.contains(' ') {
                "\t".to_owned()
            } else {
                options.indent()
            };
            split = buffer.char_at(after) == Some(closer);
        }
    }
    let first = format!("\n{indent}{extra}");
    let inserted = if split {
        format!("{first}\n{indent}")
    } else {
        first.clone()
    };
    // An explicit edit so the newline and the indentation undo together, but
    // separately from the typing run before it.
    buffer.begin_edit();
    if let Some((start, end)) = selection {
        buffer.remove(start..end, false);
    }
    buffer.insert(at, &inserted, false);
    buffer.end_edit();
    view.caret = at + first.chars().count();
    view.anchor = view.caret;
    view.goal_col = None;
}

/// Deletes the selection, or the character before the caret.
///
/// When everything before the caret on its line is spaces, it deletes back to
/// the previous tab stop instead (at most one stop's worth of spaces).
pub fn backspace(buffer: &mut Buffer, view: &mut View, options: &Options) {
    if let Some((start, end)) = view.selection() {
        buffer.replace(start..end, "", false);
        view.caret = start;
    } else if view.caret > 0 {
        let count = spaces_to_previous_stop(buffer, view.caret, options);
        buffer.remove(view.caret - count..view.caret, true);
        view.caret -= count;
    }
    view.anchor = view.caret;
    view.goal_col = None;
}

/// How many chars Backspace removes before `caret` (at least one): back to
/// the previous tab stop when only spaces precede the caret on its line.
fn spaces_to_previous_stop(buffer: &Buffer, caret: usize, options: &Options) -> usize {
    let line_start = buffer.line_start(buffer.line_of_char(caret));
    let column = caret - line_start;
    if column == 0 || !buffer.slice(line_start..caret).chars().all(|c| c == ' ') {
        return 1;
    }
    let tab = options.tab_width.max(1);
    column - (column - 1) / tab * tab
}

/// Deletes the selection, or the character after the caret.
pub fn delete_forward(buffer: &mut Buffer, view: &mut View) {
    if let Some((start, end)) = view.selection() {
        buffer.replace(start..end, "", false);
        view.caret = start;
    } else if view.caret < buffer.len_chars() {
        buffer.remove(view.caret..view.caret + 1, true);
    }
    view.anchor = view.caret;
    view.goal_col = None;
}
