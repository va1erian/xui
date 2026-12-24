#![forbid(unsafe_code)]

//! Enter's auto-indent and the dedent on a typed closer.

use super::*;

#[test]
fn enter_adds_a_level_after_an_opening_bracket() {
    for (text, expected) in [
        ("fn f() {|", "fn f() {\n    "),
        ("  call(|", "  call(\n      "),
        ("  v = [  |", "  v = [  \n      "),
    ] {
        let (mut buffer, mut view, options) = at_bar(text);
        enter(&mut buffer, &mut view, &options);
        assert_eq!(buffer.text(), expected, "{text}");
        assert_eq!(view.caret, buffer.len_chars());
    }
}

#[test]
fn enter_between_a_bracket_pair_puts_the_closer_on_its_own_line() {
    let (mut buffer, mut view, options) = at_bar("  if x {|}");
    enter(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "  if x {\n      \n  }");
    assert_eq!(view.caret, 15, "on the indented middle line");
    undo(&mut buffer, &mut view);
    assert_eq!(buffer.text(), "  if x {}", "one undo step");

    let (mut buffer, mut view, options) = at_bar("(|)");
    enter(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "(\n    \n)");

    let (mut buffer, mut view, options) = at_bar("a[|]");
    enter(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "a[\n    \n]");
}

#[test]
fn enter_does_not_split_a_mismatched_pair() {
    let (mut buffer, mut view, options) = at_bar("{|)");
    enter(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "{\n    )");
}

#[test]
fn enter_after_a_tab_indented_opener_indents_with_a_tab() {
    let (mut buffer, mut view, options) = at_bar("\tf {|}");
    enter(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "\tf {\n\t\t\n\t}");
    assert_eq!(view.caret, 7);
}

#[test]
fn enter_with_multibyte_text_before_the_caret_uses_char_offsets() {
    let (mut buffer, mut view, options) = at_bar("  é€ {|}");
    enter(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "  é€ {\n      \n  }");
    assert_eq!(view.caret, 13);
}

#[test]
fn enter_with_a_selection_looks_at_its_start_and_end() {
    let (mut buffer, mut view, options) = editor("f{abc}");
    view.anchor = 2;
    view.caret = 5;
    enter(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "f{\n    \n}");
    undo(&mut buffer, &mut view);
    assert_eq!(buffer.text(), "f{abc}");
}

#[test]
fn enter_does_not_add_a_level_when_smart_indent_is_off() {
    let options = Options {
        smart_indent: false,
        ..Options::default()
    };
    let (mut buffer, mut view, _) = at_bar("  f {|}");
    enter(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "  f {\n  }");
    assert_eq!(view.caret, 8);
}

#[test]
fn enter_in_an_empty_buffer_inserts_a_bare_newline() {
    let (mut buffer, mut view, options) = editor("");
    enter(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "\n");
    assert_eq!(view.caret, 1);
}

#[test]
fn enter_in_a_crlf_buffer_keeps_the_indent_and_adds_a_level() {
    let (mut buffer, mut view, options) = at_bar("a\r\n  b {|\r\nc");
    enter(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "a\r\n  b {\n      \r\nc");
}

#[test]
fn a_closer_on_a_whitespace_only_line_dedents_it_first() {
    let (mut buffer, mut view, options) = at_bar("{\n    |");
    type_one(&mut buffer, &mut view, &options, '}');
    assert_eq!(buffer.text(), "{\n}");
    assert_eq!(view.caret, 3);
    undo(&mut buffer, &mut view);
    assert_eq!(buffer.text(), "{\n    ", "dedent and closer undo together");

    let (mut buffer, mut view, options) = at_bar("f(\n        |");
    type_one(&mut buffer, &mut view, &options, ')');
    assert_eq!(buffer.text(), "f(\n    )");

    let (mut buffer, mut view, options) = at_bar("[\n\t|");
    type_one(&mut buffer, &mut view, &options, ']');
    assert_eq!(buffer.text(), "[\n]");
}

#[test]
fn a_closer_dedents_to_the_stop_when_off_a_stop() {
    let (mut buffer, mut view, options) = at_bar("      |");
    type_one(&mut buffer, &mut view, &options, '}');
    assert_eq!(buffer.text(), "    }");
}

#[test]
fn a_closer_elsewhere_is_typed_plainly() {
    let (mut buffer, mut view, options) = at_bar("|");
    type_one(&mut buffer, &mut view, &options, '}');
    assert_eq!(buffer.text(), "}", "nothing to dedent at column 0");

    let (mut buffer, mut view, options) = at_bar("  x|");
    type_one(&mut buffer, &mut view, &options, ')');
    assert_eq!(buffer.text(), "  x)");

    let (mut buffer, mut view, _) = at_bar("    |");
    let options = Options {
        smart_indent: false,
        ..Options::default()
    };
    type_one(&mut buffer, &mut view, &options, '}');
    assert_eq!(buffer.text(), "    }");

    let (mut buffer, mut view, options) = editor("    ab");
    view.anchor = 0;
    view.caret = 4;
    type_one(&mut buffer, &mut view, &options, '}');
    assert_eq!(buffer.text(), "}ab", "a selection is just replaced");
}
