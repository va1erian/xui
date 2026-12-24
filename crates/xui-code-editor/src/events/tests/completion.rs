//! The completion popup driven through the event mapper, the way a window
//! would: key presses, typed characters and clicks against a live offscreen
//! `Ui`.

use super::*;
use crate::completion::{Completer, Completion, CompletionItem, CompletionKind};
use crate::popup::Layout;
use crate::text::is_word_char;
use xui_core::message::Key;

mod interaction;

/// A completer that offers a fixed word list for the identifier before the
/// caret, counting chars the way the editor does.
fn words(list: &'static [&'static str]) -> impl Completer {
    move |text: &str, caret: usize| {
        let chars: Vec<char> = text.chars().collect();
        let mut start = caret;
        while start > 0 && is_word_char(chars[start - 1]) {
            start -= 1;
        }
        let items = list
            .iter()
            .map(|word| CompletionItem::new(*word, CompletionKind::Function).with_detail("fn"))
            .collect();
        Some(Completion { start, items })
    }
}

const WORDS: &[&str] = &["print", "println", "parse_int", "Point", "let", "lerp"];

fn completing(text: &str) -> EditorState {
    let mut state = state(text);
    state.completer = Some(Rc::new(words(WORDS)));
    state
}

/// Focuses `state` and puts the caret at the end of the text.
fn focus_end(state: &mut EditorState, ui: &Ui<()>, id: xui_core::backend::WidgetId) {
    handle(state, ui, id, &Event::SetFocus);
    handle(state, ui, id, &ctrl(Key::END));
}

fn type_str(state: &mut EditorState, ui: &Ui<()>, id: xui_core::backend::WidgetId, text: &str) {
    for character in text.chars() {
        handle(state, ui, id, &Event::Char(character));
    }
}

fn labels(state: &EditorState) -> Vec<String> {
    let popup = state.completion.as_ref().expect("a popup is open");
    (0..popup.len())
        .map(|row| popup.item(row).expect("row").label.clone())
        .collect()
}

fn shift(key: Key) -> Event {
    Event::KeyDown {
        key,
        modifiers: Modifiers {
            shift: true,
            ..Modifiers::NONE
        },
        repeat: 1,
        system: false,
    }
}

#[test]
fn ctrl_space_opens_the_popup() {
    with_ui(|ui, id| {
        let mut state = completing("pr");
        focus_end(&mut state, ui, id);
        assert!(state.completion.is_none());
        let outcome = handle(&mut state, ui, id, &ctrl(Key::SPACE)).expect("handled");
        assert!(!outcome.changed);
        assert_eq!(state.buffer.text(), "pr", "no space was typed");
        assert_eq!(labels(&state), ["print", "println", "parse_int"]);
    });
}

#[test]
fn ctrl_space_without_a_completer_is_not_handled() {
    with_ui(|ui, id| {
        let mut state = state("pr");
        focus_end(&mut state, ui, id);
        assert!(handle(&mut state, ui, id, &ctrl(Key::SPACE)).is_none());
        assert!(state.completion.is_none());
    });
}

#[test]
fn a_completer_with_nothing_to_offer_opens_nothing() {
    with_ui(|ui, id| {
        let mut state = state("pr");
        state.completer = Some(Rc::new(|_: &str, _: usize| None::<Completion>));
        focus_end(&mut state, ui, id);
        handle(&mut state, ui, id, &ctrl(Key::SPACE)).expect("handled");
        assert!(state.completion.is_none());
        type_str(&mut state, ui, id, "o");
        assert!(state.completion.is_none(), "auto-trigger asks too");
    });
}

#[test]
fn ctrl_space_with_nothing_matching_the_word_opens_nothing() {
    with_ui(|ui, id| {
        let mut state = completing("zzz");
        focus_end(&mut state, ui, id);
        handle(&mut state, ui, id, &ctrl(Key::SPACE)).expect("handled");
        assert!(state.completion.is_none());
    });
}

#[test]
fn ctrl_space_after_a_non_word_char_offers_everything() {
    with_ui(|ui, id| {
        let mut state = completing("x = ");
        focus_end(&mut state, ui, id);
        handle(&mut state, ui, id, &ctrl(Key::SPACE)).expect("handled");
        assert_eq!(labels(&state).len(), WORDS.len());
    });
}

#[test]
fn typing_opens_the_popup_from_the_second_identifier_char() {
    with_ui(|ui, id| {
        let mut state = completing("");
        focus_end(&mut state, ui, id);
        type_str(&mut state, ui, id, "p");
        assert!(state.completion.is_none(), "one char is not enough");
        type_str(&mut state, ui, id, "r");
        assert_eq!(labels(&state), ["print", "println", "parse_int"]);
    });
}

#[test]
fn the_word_length_counts_chars_before_the_caret_not_the_line() {
    with_ui(|ui, id| {
        let mut state = completing("p ");
        focus_end(&mut state, ui, id);
        type_str(&mut state, ui, id, "r");
        assert!(state.completion.is_none(), "the word is `r` alone");
        type_str(&mut state, ui, id, "i");
        assert!(state.completion.is_some(), "`ri` is two chars");
    });
}

#[test]
fn a_dot_or_a_double_colon_opens_the_popup_at_once() {
    with_ui(|ui, id| {
        let mut state = completing("obj");
        focus_end(&mut state, ui, id);
        type_str(&mut state, ui, id, ".");
        assert_eq!(labels(&state).len(), WORDS.len());
        assert_eq!(state.completion.as_ref().expect("open").start(), 4);

        let mut state = completing("mod");
        focus_end(&mut state, ui, id);
        type_str(&mut state, ui, id, ":");
        assert!(state.completion.is_none(), "one colon is not a path");
        type_str(&mut state, ui, id, ":");
        assert_eq!(labels(&state).len(), WORDS.len());
    });
}

#[test]
fn a_non_identifier_char_closes_the_popup() {
    with_ui(|ui, id| {
        let mut state = completing("pr");
        focus_end(&mut state, ui, id);
        handle(&mut state, ui, id, &ctrl(Key::SPACE));
        assert!(state.completion.is_some());
        type_str(&mut state, ui, id, " ");
        assert!(state.completion.is_none());
        assert_eq!(state.buffer.text(), "pr ");
    });
}

#[test]
fn typing_narrows_the_list_and_no_match_closes_it() {
    with_ui(|ui, id| {
        let mut state = completing("pr");
        focus_end(&mut state, ui, id);
        handle(&mut state, ui, id, &ctrl(Key::SPACE));
        type_str(&mut state, ui, id, "int");
        assert_eq!(
            labels(&state),
            ["println", "parse_int"],
            "`print` is complete, so it is left out"
        );
        type_str(&mut state, ui, id, "l");
        assert_eq!(labels(&state), ["println"]);
        type_str(&mut state, ui, id, "x");
        assert!(state.completion.is_none(), "nothing matches `printlx`");
    });
}
