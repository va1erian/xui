#![forbid(unsafe_code)]

//! Tab, Shift+Tab and Backspace against the tab stops.

use super::*;

#[test]
fn tab_inserts_up_to_the_next_tab_stop() {
    let (mut buffer, mut view, options) = at_bar("ab|c");
    assert!(indent(&mut buffer, &mut view, &options));
    assert_eq!(buffer.text(), "ab  c");
    assert_eq!(view.caret, 4);

    let (mut buffer, mut view, options) = at_bar("|abc");
    indent(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "    abc", "a full level at a stop");

    let (mut buffer, mut view, options) = at_bar("abcd|");
    indent(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "abcd    ");
    undo(&mut buffer, &mut view);
    assert_eq!(buffer.text(), "abcd", "one undo step");
}

#[test]
fn tab_stops_count_a_tab_char_by_display_column() {
    let (mut buffer, mut view, options) = at_bar("\t|x");
    indent(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "\t    x", "the tab already reached column 4");

    let (mut buffer, mut view, options) = at_bar("a\t|x");
    indent(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "a\t    x");

    let (mut buffer, mut view, options) = at_bar("  \t |x");
    indent(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "  \t    x", "column 5 needs 3 more");
}

#[test]
fn tab_stops_count_chars_not_bytes() {
    let (mut buffer, mut view, options) = at_bar("é€|x");
    indent(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "é€  x");
    assert_eq!(view.caret, 4);
}

#[test]
fn tab_in_an_empty_buffer_and_with_another_width() {
    let (mut buffer, mut view, options) = editor("");
    assert!(indent(&mut buffer, &mut view, &options));
    assert_eq!(buffer.text(), "    ");

    let options = Options {
        tab_width: 2,
        ..Options::default()
    };
    let (mut buffer, mut view, _) = at_bar("a|");
    indent(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "a ");
}

#[test]
fn tab_replaces_a_selection_inside_one_line() {
    let (mut buffer, mut view, options) = editor("ab cd ef");
    view.anchor = 3;
    view.caret = 5;
    assert!(indent(&mut buffer, &mut view, &options));
    assert_eq!(
        buffer.text(),
        "ab   ef",
        "replaced by the stop from column 3"
    );
    assert_eq!(view.selection(), None);
    assert_eq!(view.caret, 4);
    undo(&mut buffer, &mut view);
    assert_eq!(buffer.text(), "ab cd ef", "one undo step");

    // A reversed selection behaves the same.
    let (mut buffer, mut view, options) = editor("ab cd ef");
    view.anchor = 5;
    view.caret = 3;
    indent(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "ab   ef");
}

#[test]
fn tab_on_a_whole_line_selection_without_its_newline_replaces_it() {
    let (mut buffer, mut view, options) = editor("one\ntwo");
    view.anchor = 0;
    view.caret = 3;
    indent(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "    \ntwo");
}

#[test]
fn tab_on_a_selection_spanning_lines_indents_each_line_and_keeps_it() {
    let (mut buffer, mut view, options) = editor("ab\ncd\nef");
    view.anchor = 1;
    view.caret = 7;
    indent(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "    ab\n    cd\n    ef");
    assert_eq!(view.anchor, 5, "anchor followed its char");
    assert_eq!(view.caret, 19, "caret followed its char");

    let (mut buffer, mut view, options) = editor("ab\ncd\nef");
    view.anchor = 7;
    view.caret = 1;
    indent(&mut buffer, &mut view, &options);
    assert_eq!(
        (view.anchor, view.caret),
        (19, 5),
        "reversed keeps direction"
    );
}

#[test]
fn tab_on_a_selection_ending_at_a_line_start_skips_that_line() {
    let (mut buffer, mut view, options) = editor("ab\ncd\nef");
    view.anchor = 0;
    view.caret = 6;
    indent(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "    ab\n    cd\nef");
    assert_eq!(view.anchor, 0);
    assert_eq!(view.caret, 14, "still ends at the start of `ef`");

    // Starting mid-line and ending at the next line start indents only the first.
    let (mut buffer, mut view, options) = editor("abc\ndef");
    view.anchor = 1;
    view.caret = 4;
    indent(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "    abc\ndef");
}

#[test]
fn tab_on_a_crlf_selection_indents_by_lines() {
    let (mut buffer, mut view, options) = editor("a\r\nb\r\nc");
    view.anchor = 0;
    view.caret = buffer.len_chars();
    indent(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "    a\r\n    b\r\n    c");
}

#[test]
fn shift_tab_keeps_the_caret_at_the_same_place_in_the_text() {
    let (mut buffer, mut view, options) = at_bar("        ab|c");
    outdent(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "    abc");
    assert_eq!(view.caret, 6, "still after `ab`");

    // A caret inside the removed whitespace lands at the line start.
    let (mut buffer, mut view, options) = at_bar("  |  x");
    outdent(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "x");
    assert_eq!(view.caret, 0);

    // Mixed leading whitespace, tab first.
    let (mut buffer, mut view, options) = at_bar("\t  y|");
    outdent(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "  y");
    assert_eq!(view.caret, 3);
}

#[test]
fn shift_tab_on_an_empty_buffer_or_unindented_line_changes_nothing() {
    let (mut buffer, mut view, options) = editor("");
    assert!(!outdent(&mut buffer, &mut view, &options));
    let (mut buffer, mut view, options) = at_bar("|x");
    assert!(!outdent(&mut buffer, &mut view, &options));
    assert!(!buffer.can_undo());
}

#[test]
fn backspace_in_leading_spaces_goes_back_to_the_previous_stop() {
    let options = Options::default();
    let (mut buffer, mut view, _) = at_bar("      |x");
    backspace(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "    x", "col 6 -> col 4");
    assert_eq!(view.caret, 4);
    backspace(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "x", "col 4 -> col 0");
    assert_eq!(view.caret, 0);
    undo(&mut buffer, &mut view);
    assert_eq!(buffer.text(), "      x", "the run undoes together");
}

#[test]
fn backspace_deletes_one_space_when_one_is_all_that_is_left_to_the_stop() {
    let (mut buffer, mut view, options) = at_bar("     |x");
    backspace(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "    x");
    assert!(view.caret == 4);
}

#[test]
fn backspace_after_text_or_a_tab_char_deletes_one_char() {
    let (mut buffer, mut view, options) = at_bar("    a  |");
    backspace(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "    a ");

    let (mut buffer, mut view, options) = at_bar("\t  |x");
    backspace(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "	 x", "mixed whitespace: one char");

    let (mut buffer, mut view, options) = at_bar("\t|x");
    backspace(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "x");
}

#[test]
fn backspace_at_a_line_start_joins_lines_and_at_the_buffer_start_does_nothing() {
    let (mut buffer, mut view, options) = at_bar("ab\n|    cd");
    backspace(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "ab    cd");
    assert_eq!(view.caret, 2);

    let (mut buffer, mut view, options) = at_bar("|  x");
    backspace(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "  x");
    assert!(!buffer.can_undo());

    let (mut buffer, mut view, options) = editor("");
    backspace(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "");
}

#[test]
fn backspace_stop_is_per_line_and_counts_chars_not_bytes() {
    let (mut buffer, mut view, options) = at_bar("é€\n      |z");
    backspace(&mut buffer, &mut view, &options);
    assert_eq!(buffer.text(), "é€\n    z");
    assert_eq!(view.caret, 7);
}
