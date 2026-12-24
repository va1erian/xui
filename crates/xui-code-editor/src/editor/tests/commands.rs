#![forbid(unsafe_code)]

//! The completion, clipboard, find and Edit menu API on a live widget.

#[test]
fn the_completion_api_opens_closes_and_survives_programmatic_edits() {
    use std::rc::Rc;

    use xui_canvas::OffscreenBackend;
    use xui_core::app::{App, Ui, run_app};
    use xui_core::backend::PlatformSpec;
    use xui_core::geometry::Rect;
    use xui_core::units::Dip;

    use crate::{Completion, CompletionItem, CompletionKind};

    struct Empty;
    impl App for Empty {
        type Msg = ();
        fn update(&mut self, _msg: (), _ui: &mut Ui<()>) {}
    }

    run_app(
        Rc::new(OffscreenBackend::new()),
        PlatformSpec::new("completion").size(Dip(200.0), Dip(100.0)),
        |ui| {
            let editor = crate::Editor::<()>::new(ui, Rect::new(0, 0, 200, 100)).expect("editor");
            editor.set_text("pr");
            editor.set_caret(2);
            assert!(!editor.trigger_completion(), "no completer yet");
            assert!(!editor.is_completing());

            editor.set_completer(|_: &str, caret: usize| {
                Some(Completion {
                    start: caret.saturating_sub(2),
                    items: vec![CompletionItem::new("print", CompletionKind::Function)],
                })
            });
            assert!(editor.trigger_completion());
            assert!(editor.is_completing());
            editor.close_completion();
            assert!(!editor.is_completing());

            assert!(editor.trigger_completion());
            editor.set_text("pr");
            assert!(!editor.is_completing(), "replacing the text closes it");

            editor.set_caret(2);
            assert!(editor.trigger_completion());
            editor.replace(0, 2, "pri");
            assert!(!editor.is_completing(), "a programmatic edit closes it");

            editor.set_caret(3);
            assert!(editor.trigger_completion());
            editor.clear_completer();
            assert!(!editor.is_completing(), "dropping the completer closes it");
            assert!(!editor.trigger_completion());
            Empty
        },
    )
    .expect("run_app");
}

#[test]
fn the_default_clipboard_is_the_windows_portable_one() {
    use std::rc::Rc;

    use xui_canvas::OffscreenBackend;
    use xui_core::app::{App, Ui, run_app};
    use xui_core::backend::PlatformSpec;
    use xui_core::geometry::Rect;
    use xui_core::units::Dip;

    struct Empty;
    impl App for Empty {
        type Msg = ();
        fn update(&mut self, _msg: (), _ui: &mut Ui<()>) {}
    }

    run_app(
        Rc::new(OffscreenBackend::new()),
        PlatformSpec::new("clipboard").size(Dip(200.0), Dip(100.0)),
        |ui| {
            let editor = crate::Editor::<()>::new(ui, Rect::new(0, 0, 200, 100)).expect("editor");
            editor.set_text("hello");
            editor.select_all();
            assert!(editor.copy());
            assert_eq!(ui.clipboard_text().as_deref(), Some("hello"));
            ui.set_clipboard_text("world");
            assert!(editor.paste());
            assert_eq!(editor.text(), "world");
            Empty
        },
    )
    .expect("run_app");
}

#[test]
fn command_state_queries_follow_the_buffer_and_clipboard() {
    use std::rc::Rc;

    use xui_canvas::OffscreenBackend;
    use xui_core::app::{App, Ui, run_app};
    use xui_core::backend::PlatformSpec;
    use xui_core::geometry::Rect;
    use xui_core::units::Dip;

    use crate::Clipboard;
    use crate::platform::InProcessClipboard;

    struct Empty;
    impl App for Empty {
        type Msg = ();
        fn update(&mut self, _msg: (), _ui: &mut Ui<()>) {}
    }

    run_app(
        Rc::new(OffscreenBackend::new()),
        PlatformSpec::new("queries").size(Dip(200.0), Dip(100.0)),
        |ui| {
            let editor = crate::Editor::<()>::new(ui, Rect::new(0, 0, 200, 100)).expect("editor");
            editor.set_clipboard(InProcessClipboard);
            InProcessClipboard.set_text("");
            assert!(editor.is_empty());
            assert!(!editor.can_undo() && !editor.can_redo() && !editor.can_paste());
            assert!(!editor.insert_text(""), "an empty insert is a no-op");
            assert!(!editor.can_undo());
            assert!(editor.insert_text("hi"));
            assert!(!editor.is_empty() && editor.can_undo());
            assert!(editor.undo());
            assert!(editor.can_redo());
            InProcessClipboard.set_text("x");
            assert!(editor.can_paste());
            Empty
        },
    )
    .expect("run_app");
}

#[test]
fn with_clipboard_installs_the_given_clipboard() {
    use std::rc::Rc;

    use xui_canvas::OffscreenBackend;
    use xui_core::app::{App, Ui, run_app};
    use xui_core::backend::PlatformSpec;
    use xui_core::geometry::Rect;
    use xui_core::units::Dip;

    use crate::Clipboard;

    struct Host;
    impl Clipboard for Host {
        fn text(&self) -> Option<String> {
            Some("from the host".to_owned())
        }
        fn set_text(&self, _text: &str) {}
    }

    struct Empty;
    impl App for Empty {
        type Msg = ();
        fn update(&mut self, _msg: (), _ui: &mut Ui<()>) {}
    }

    run_app(
        Rc::new(OffscreenBackend::new()),
        PlatformSpec::new("clipboard").size(Dip(200.0), Dip(100.0)),
        |ui| {
            let editor = crate::Editor::<()>::new(ui, Rect::new(0, 0, 200, 100))
                .expect("editor")
                .with_clipboard(Host);
            assert_eq!(
                editor.state.borrow().clipboard.text().as_deref(),
                Some("from the host")
            );
            Empty
        },
    )
    .expect("run_app");
}

#[test]
fn repeated_find_previous_walks_back_through_the_matches() {
    use std::rc::Rc;

    use xui_canvas::OffscreenBackend;
    use xui_core::backend::PlatformSpec;
    use xui_core::geometry::Rect;
    use xui_core::units::Dip;
    use xui_core::{App, run_app};

    use crate::find::Query;

    struct Empty;

    impl App for Empty {
        type Msg = ();
        fn update(&mut self, _msg: (), _ui: &mut xui_core::Ui<()>) {}
    }

    run_app(
        Rc::new(OffscreenBackend::new()),
        PlatformSpec::new("find").size(Dip(300.0), Dip(200.0)),
        |ui| {
            let editor = crate::Editor::new(ui, Rect::new(0, 0, 300, 200)).expect("editor");
            editor.set_text("ab ab ab");
            let query = Query::literal("ab");
            let mut seen = Vec::new();
            for _ in 0..4 {
                assert!(editor.find_next(&query, true, false).expect("valid"));
                seen.push(editor.selection().expect("selected"));
            }
            assert_eq!(seen, [(6, 8), (3, 5), (0, 2), (6, 8)]);
            let mut seen = Vec::new();
            for _ in 0..3 {
                assert!(editor.find_next(&query, true, true).expect("valid"));
                seen.push(editor.selection().expect("selected"));
            }
            assert_eq!(seen, [(0, 2), (3, 5), (6, 8)]);
            Empty
        },
    )
    .expect("run_app");
}

#[test]
fn programmatic_edits_and_find_work_on_a_live_widget() {
    use std::cell::RefCell;
    use std::rc::Rc;

    use xui_canvas::OffscreenBackend;
    use xui_core::backend::PlatformSpec;
    use xui_core::geometry::Rect;
    use xui_core::units::Dip;
    use xui_core::{App, run_app};

    use crate::find::Query;

    struct Empty;

    impl App for Empty {
        type Msg = ();
        fn update(&mut self, _msg: (), _ui: &mut xui_core::Ui<()>) {}
    }

    let check = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&check);
    run_app(
        Rc::new(OffscreenBackend::new()),
        PlatformSpec::new("edits").size(Dip(300.0), Dip(200.0)),
        move |ui| {
            let editor = crate::Editor::new(ui, Rect::new(0, 0, 300, 200)).expect("editor");
            assert!(editor.insert_text("fn form_load() {\n}\n"));
            assert_eq!(editor.text(), "fn form_load() {\n}\n");

            let query = Query::literal("form_load");
            assert!(editor.find_next(&query, true, true).expect("valid query"));
            assert_eq!(editor.selection(), Some((3, 12)));
            assert!(editor.replace(3, 12, "form_resize"));
            assert_eq!(editor.text(), "fn form_resize() {\n}\n");

            editor.set_caret(0);
            assert_eq!(editor.caret(), 0);
            *sink.borrow_mut() = Some(());
            Empty
        },
    )
    .expect("run_app");
    assert!(check.borrow().is_some());
}

#[test]
fn the_edit_menu_commands_change_and_restore_the_buffer() {
    use std::cell::RefCell;
    use std::rc::Rc;

    use xui_canvas::OffscreenBackend;
    use xui_core::backend::PlatformSpec;
    use xui_core::geometry::Rect;
    use xui_core::units::Dip;
    use xui_core::{App, run_app};

    struct Empty;
    impl App for Empty {
        type Msg = ();
        fn update(&mut self, _msg: (), _ui: &mut xui_core::Ui<()>) {}
    }

    let check = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&check);
    run_app(
        Rc::new(OffscreenBackend::new()),
        PlatformSpec::new("edit-menu").size(Dip(300.0), Dip(200.0)),
        move |ui| {
            let editor = crate::Editor::new(ui, Rect::new(0, 0, 300, 200))
                .expect("editor")
                // The thread-local clipboard, so the test neither needs an OS
                // clipboard (headless CI) nor clobbers the developer's.
                .with_clipboard(crate::platform::InProcessClipboard);
            editor.set_text("hello world");
            editor.select_all();
            assert!(editor.cut(), "cut removed the selection");
            assert_eq!(editor.text(), "");
            assert!(editor.paste(), "paste restored it");
            assert_eq!(editor.text(), "hello world");
            assert!(editor.undo(), "undo removed the paste");
            assert_eq!(editor.text(), "");
            assert!(editor.redo(), "redo re-applied the paste");
            assert_eq!(editor.text(), "hello world");

            // Copy keeps the text; delete_selection clears it.
            editor.select(0, 5);
            assert!(editor.copy(), "copy found a selection");
            assert!(editor.delete_selection(), "delete cleared the selection");
            assert_eq!(editor.text(), " world");
            *sink.borrow_mut() = Some(());
            Empty
        },
    )
    .expect("run_app");
    assert!(check.borrow().is_some());
}
