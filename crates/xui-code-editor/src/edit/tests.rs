#![forbid(unsafe_code)]

//! Unit tests of the edit operations.

mod enter;
mod tab;

use super::*;
use crate::platform::{Clipboard, InProcessClipboard};

fn editor(text: &str) -> (Buffer, View, Options) {
    let buffer = Buffer::new(text);
    let mut view = View::new();
    view.caret = buffer.len_chars();
    view.anchor = view.caret;
    (buffer, view, Options::default())
}

fn place(view: &mut View, caret: usize) {
    view.caret = caret;
    view.anchor = caret;
}

/// `text` with the caret at the `|` (removed), and the options defaults.
fn at_bar(text: &str) -> (Buffer, View, Options) {
    let caret = text
        .chars()
        .position(|c| c == '|')
        .expect("a | marks the caret");
    let (buffer, mut view, options) = editor(&text.replacen('|', "", 1));
    place(&mut view, caret);
    (buffer, view, options)
}

fn type_one(buffer: &mut Buffer, view: &mut View, options: &Options, character: char) {
    type_char(buffer, view, options, character);
}

#[test]
fn typing_replaces_the_selection() {
    let (mut buffer, mut view, _) = editor("hello world");
    view.anchor = 0;
    view.caret = 5;
    type_text(&mut buffer, &mut view, "bye");
    assert_eq!(buffer.text(), "bye world");
    assert_eq!(view.caret, 3);
    assert_eq!(view.selection(), None);
}

#[test]
fn enter_copies_the_current_indent() {
    let (mut buffer, mut view, _) = editor("    let x = 1;");
    place(&mut view, 4);
    enter(&mut buffer, &mut view, &Options::default());
    assert_eq!(buffer.text(), "    \n    let x = 1;");
    assert_eq!(view.caret, 9);
}

#[test]
fn enter_replaces_the_selection() {
    let (mut buffer, mut view, _) = editor("xabcx");
    view.anchor = 1;
    view.caret = 4;
    enter(&mut buffer, &mut view, &Options::default());
    assert_eq!(
        buffer.text(),
        "x
x"
    );
    assert_eq!(view.caret, 2);
    assert_eq!(view.selection(), None);
    undo(&mut buffer, &mut view);
    assert_eq!(buffer.text(), "xabcx", "one undo step");
}

#[test]
fn indent_and_outdent_report_whether_the_text_changed() {
    let (mut buffer, mut view, options) = editor("a");
    place(&mut view, 0);
    assert!(indent(&mut buffer, &mut view, &options));
    assert!(outdent(&mut buffer, &mut view, &options));
    assert!(
        !outdent(&mut buffer, &mut view, &options),
        "nothing to remove"
    );
}

#[test]
fn backspace_deletes_the_selection_or_one_char() {
    let (mut buffer, mut view, _) = editor("abc");
    view.anchor = 0;
    view.caret = 2;
    backspace(&mut buffer, &mut view, &Options::default());
    assert_eq!(buffer.text(), "c");
    assert_eq!(view.caret, 0);

    let (mut buffer, mut view, _) = editor("abc");
    place(&mut view, 3);
    backspace(&mut buffer, &mut view, &Options::default());
    assert_eq!(buffer.text(), "ab");
    assert_eq!(view.caret, 2);
}

#[test]
fn delete_forward_removes_the_char_after_the_caret() {
    let (mut buffer, mut view, _) = editor("abc");
    place(&mut view, 1);
    delete_forward(&mut buffer, &mut view);
    assert_eq!(buffer.text(), "ac");
    assert_eq!(view.caret, 1);
}

#[test]
fn indent_moves_every_selected_line_and_undoes_once() {
    let (mut buffer, mut view, options) = editor("a\nb\nc");
    view.anchor = 0;
    view.caret = buffer.len_chars();
    indent(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "    a\n    b\n    c");
    assert_eq!(view.anchor, 0);
    assert_eq!(view.caret, buffer.len_chars());
    undo(&mut buffer, &mut view);
    assert_eq!(buffer.text(), "a\nb\nc");
}

#[test]
fn indent_without_a_selection_inserts_at_the_caret() {
    let (mut buffer, mut view, options) = editor("ab");
    place(&mut view, 1);
    indent(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "a   b");
    assert_eq!(view.caret, 4);
}

#[test]
fn outdent_removes_a_level_from_each_selected_line() {
    let (mut buffer, mut view, options) = editor("    a\n\tb\nc");
    view.anchor = 0;
    view.caret = buffer.len_chars();
    outdent(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "a\nb\nc");
    undo(&mut buffer, &mut view);
    assert_eq!(buffer.text(), "    a\n\tb\nc");
}

#[test]
fn outdent_without_a_selection_uses_the_caret_line() {
    let (mut buffer, mut view, options) = editor("one\n    two");
    place(&mut view, buffer.len_chars());
    outdent(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "one\ntwo");
}

#[test]
fn copy_takes_the_selection_or_the_whole_line() {
    let clipboard = InProcessClipboard;
    let (buffer, mut view, _) = editor("one\ntwo");
    view.anchor = 0;
    view.caret = 3;
    assert!(copy(&buffer, &view, &clipboard));
    assert_eq!(clipboard.text().as_deref(), Some("one"));

    view.anchor = 4;
    view.caret = 4;
    assert!(copy(&buffer, &view, &clipboard));
    assert_eq!(clipboard.text().as_deref(), Some("two"));
}

#[test]
fn cut_removes_the_selection_or_the_whole_line() {
    let clipboard = InProcessClipboard;
    let (mut buffer, mut view, _) = editor("one\ntwo");
    place(&mut view, 4);
    assert!(cut(&mut buffer, &mut view, &clipboard));
    assert_eq!(buffer.text(), "one\n");
    assert_eq!(clipboard.text().as_deref(), Some("two"));
    undo(&mut buffer, &mut view);
    assert_eq!(buffer.text(), "one\ntwo");
}

#[test]
fn paste_replaces_the_selection() {
    let clipboard = InProcessClipboard;
    clipboard.set_text("X");
    let (mut buffer, mut view, _) = editor("one");
    place(&mut view, 1);
    assert!(paste(&mut buffer, &mut view, &clipboard));
    assert_eq!(buffer.text(), "oXne");
    assert_eq!(view.caret, 2);
}

#[test]
fn undo_and_redo_drive_the_view_caret() {
    let (mut buffer, mut view, _) = editor("");
    type_text(&mut buffer, &mut view, "ab");
    undo(&mut buffer, &mut view);
    assert_eq!(buffer.text(), "");
    assert_eq!(view.caret, 0);
    redo(&mut buffer, &mut view);
    assert_eq!(buffer.text(), "ab");
    assert_eq!(view.caret, 2);
}
