#![forbid(unsafe_code)]

//! Tests of the event mapper against a live offscreen `Ui`.

mod completion;
mod gutter;
mod wheel;

use std::cell::RefCell;
use std::rc::Rc;

use xui_canvas::OffscreenBackend;
use xui_core::backend::{Event, NodeKind, NodeSpec, PlatformSpec};
use xui_core::geometry::Rect;
use xui_core::message::{Modifiers, MouseButton};
use xui_core::units::Dip;
use xui_core::{App, Ui, run_app};

use super::{handle, viewport};
use crate::options::Options;
use crate::platform::InProcessClipboard;
use crate::state::{EditorState, Effect};

struct Empty;

impl App for Empty {
    type Msg = ();
    fn update(&mut self, _msg: (), _ui: &mut Ui<()>) {}
}

/// Runs `check` with a live offscreen `Ui` and an editor-sized node.
fn with_ui(check: impl FnOnce(&Ui<()>, xui_core::backend::WidgetId) + 'static) {
    let check = Rc::new(RefCell::new(Some(check)));
    run_app(
        Rc::new(OffscreenBackend::new()),
        PlatformSpec::new("events").size(Dip(300.0), Dip(200.0)),
        move |ui| {
            let id = ui
                .create_node(&NodeSpec::new(NodeKind::Custom, Rect::new(0, 0, 300, 200)))
                .expect("node");
            if let Some(check) = check.borrow_mut().take() {
                check(ui, id);
            }
            Empty
        },
    )
    .expect("run_app");
}

fn state(text: &str) -> EditorState {
    EditorState::new(text, Options::default(), Box::new(InProcessClipboard))
}

/// A state that highlights Rhai, for the token-sync tests.
#[cfg(feature = "rhai-syntax")]
fn rhai_state(text: &str) -> EditorState {
    EditorState::with_highlighter(
        text,
        Options::default(),
        Box::new(InProcessClipboard),
        Box::new(crate::lexer::RhaiHighlighter),
    )
}

#[test]
fn focus_and_capture_are_deferred_not_called_under_the_borrow() {
    // The canvas backend delivers SetFocus / CaptureChanged synchronously
    // back into the mapper, so the handler must only record them.
    with_ui(|ui, id| {
        let mut state = state("hello\nworld");
        let press = Event::MouseDown {
            x: 80,
            y: 5,
            button: MouseButton::Left,
            modifiers: Modifiers::default(),
        };
        handle(&mut state, ui, id, &press).expect("press is handled");
        assert_eq!(state.effects, [Effect::Focus, Effect::Capture]);
        assert!(state.focused);

        state.effects.clear();
        let release = Event::MouseUp {
            x: 80,
            y: 5,
            button: MouseButton::Left,
            modifiers: Modifiers::default(),
        };
        handle(&mut state, ui, id, &release).expect("release is handled");
        assert_eq!(state.effects, [Effect::ReleaseCapture]);
    });
}

/// A clipboard shared with the test, so it can see what was copied and
/// choose what is pasted.
#[derive(Clone, Default)]
struct Recording(Rc<RefCell<String>>);

impl crate::platform::Clipboard for Recording {
    fn text(&self) -> Option<String> {
        let text = self.0.borrow();
        (!text.is_empty()).then(|| text.clone())
    }

    fn set_text(&self, text: &str) {
        *self.0.borrow_mut() = text.to_owned();
    }
}

fn ctrl(key: xui_core::message::Key) -> Event {
    Event::KeyDown {
        key,
        modifiers: xui_core::message::Modifiers {
            ctrl: true,
            ..xui_core::message::Modifiers::NONE
        },
        repeat: 1,
        system: false,
    }
}

fn key_down(key: xui_core::message::Key) -> Event {
    Event::KeyDown {
        key,
        modifiers: xui_core::message::Modifiers::NONE,
        repeat: 1,
        system: false,
    }
}

#[test]
fn keys_that_change_nothing_do_not_report_a_change() {
    use xui_core::message::Key;

    with_ui(|ui, id| {
        let mut state = state("hello");
        handle(&mut state, ui, id, &Event::SetFocus);
        // Home, then Backspace at the top: the text is untouched.
        handle(&mut state, ui, id, &key_down(Key::HOME));
        let outcome = handle(&mut state, ui, id, &key_down(Key::BACK)).expect("handled");
        assert!(!outcome.changed, "Backspace at the start deletes nothing");
        handle(&mut state, ui, id, &key_down(Key::END));
        let outcome = handle(&mut state, ui, id, &key_down(Key::DELETE)).expect("handled");
        assert!(!outcome.changed, "Delete at the end deletes nothing");
        // Undo with no history is not a change either.
        let outcome = handle(&mut state, ui, id, &ctrl(Key::Z)).expect("handled");
        assert!(!outcome.changed);
        // A copy with the selection empty leaves the text alone.
        let outcome = handle(&mut state, ui, id, &ctrl(Key::C)).expect("handled");
        assert!(!outcome.changed);
    });
}

#[test]
fn tapping_ctrl_does_not_split_a_typing_run() {
    with_ui(|ui, id| {
        let mut state = state("");
        state.focused = true;
        handle(&mut state, ui, id, &Event::Char('a'));
        handle(&mut state, ui, id, &ctrl(xui_core::message::Key::CONTROL));
        handle(&mut state, ui, id, &Event::Char('b'));
        handle(&mut state, ui, id, &ctrl(xui_core::message::Key::Z));
        assert_eq!(state.buffer.text(), "", "one undo step");
    });
}

#[test]
fn edits_undo_and_redo_report_a_change() {
    use xui_core::message::Key;

    with_ui(|ui, id| {
        let mut state = state("hello");
        handle(&mut state, ui, id, &Event::SetFocus);
        handle(&mut state, ui, id, &key_down(Key::END));
        let outcome = handle(&mut state, ui, id, &key_down(Key::BACK)).expect("handled");
        assert!(outcome.changed);
        assert_eq!(state.buffer.text(), "hell");
        let outcome = handle(&mut state, ui, id, &ctrl(Key::Z)).expect("handled");
        assert!(outcome.changed);
        assert_eq!(state.buffer.text(), "hello");
        let outcome = handle(&mut state, ui, id, &ctrl(Key::Y)).expect("handled");
        assert!(outcome.changed);
        assert_eq!(state.buffer.text(), "hell");
    });
}

#[test]
fn copy_and_paste_go_through_an_injected_clipboard() {
    use xui_core::message::Key;

    with_ui(|ui, id| {
        let clipboard = Recording::default();
        let mut state = EditorState::new("hello", Options::default(), Box::new(clipboard.clone()));
        handle(&mut state, ui, id, &Event::SetFocus);
        handle(&mut state, ui, id, &ctrl(Key::A));
        handle(&mut state, ui, id, &ctrl(Key::C));
        assert_eq!(
            *clipboard.0.borrow(),
            "hello",
            "copy reached the injected clipboard"
        );

        *clipboard.0.borrow_mut() = "bye".to_owned();
        handle(&mut state, ui, id, &ctrl(Key::A));
        handle(&mut state, ui, id, &ctrl(Key::V));
        assert_eq!(
            state.buffer.text(),
            "bye",
            "paste read the injected clipboard"
        );
    });
}

#[test]
fn tab_and_shift_tab_report_a_change() {
    use xui_core::message::{Key, Modifiers};

    with_ui(|ui, id| {
        let mut state = state("a");
        handle(&mut state, ui, id, &Event::SetFocus);
        let key = |shift| Event::KeyDown {
            key: Key::TAB,
            modifiers: Modifiers {
                shift,
                ..Modifiers::NONE
            },
            repeat: 1,
            system: false,
        };
        let indented = handle(&mut state, ui, id, &key(false)).expect("tab");
        assert!(indented.changed);
        let outdented = handle(&mut state, ui, id, &key(true)).expect("shift+tab");
        assert!(outdented.changed);
        let nothing = handle(&mut state, ui, id, &key(true)).expect("shift+tab");
        assert!(!nothing.changed, "no indent left to remove");
    });
}

#[test]
fn tab_enter_backspace_and_closers_indent_like_a_code_editor() {
    use xui_core::message::Key;

    with_ui(|ui, id| {
        let mut state = state("  ");
        handle(&mut state, ui, id, &Event::SetFocus);
        handle(&mut state, ui, id, &key_down(Key::END));
        handle(&mut state, ui, id, &key_down(Key::TAB));
        assert_eq!(state.buffer.text(), "    ", "up to the next stop");

        handle(&mut state, ui, id, &Event::Char('{'));
        handle(&mut state, ui, id, &Event::Char('}'));
        handle(&mut state, ui, id, &key_down(Key::LEFT));
        let enter = handle(&mut state, ui, id, &key_down(Key::RETURN)).expect("enter");
        assert!(enter.changed);
        let lines = |state: &EditorState| {
            state
                .buffer
                .text()
                .lines()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        assert_eq!(lines(&state), ["    {", "        ", "    }"]);

        handle(&mut state, ui, id, &key_down(Key::BACK));
        assert_eq!(lines(&state), ["    {", "    ", "    }"], "back to a stop");
        handle(&mut state, ui, id, &Event::Char('}'));
        assert_eq!(lines(&state), ["    {", "}", "    }"], "dedented");
    });
}

#[test]
fn typing_while_focused_changes_the_text() {
    with_ui(|ui, id| {
        let mut state = state("");
        handle(&mut state, ui, id, &Event::SetFocus);
        let outcome = handle(&mut state, ui, id, &Event::Char('x')).expect("char is handled");
        assert!(outcome.changed);
        assert_eq!(state.buffer.text(), "x");
    });
}

#[cfg(feature = "rhai-syntax")]
#[test]
fn typing_keeps_the_highlight_in_sync() {
    use crate::lexer::TokenClass;

    with_ui(|ui, id| {
        let mut state = rhai_state("let x = 1;");
        handle(&mut state, ui, id, &Event::SetFocus);
        handle(&mut state, ui, id, &Event::Char('/')).expect("first slash");
        handle(&mut state, ui, id, &Event::Char('/')).expect("second slash");
        assert_eq!(state.buffer.text(), "//let x = 1;");
        let classes: Vec<TokenClass> = state
            .highlight
            .tokens(0)
            .iter()
            .map(|token| token.class)
            .collect();
        assert_eq!(classes, [TokenClass::Comment]);
    });
}
