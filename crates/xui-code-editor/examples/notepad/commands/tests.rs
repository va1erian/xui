#![forbid(unsafe_code)]

//! The breakpoint and symbol commands, on the notepad's real widgets.

use std::rc::Rc;

use xui_canvas::OffscreenBackend;
use xui_code_editor::Symbol;
use xui_core::app::{App, Ui, run_app};
use xui_core::backend::PlatformSpec;
use xui_core::geometry::Point;
use xui_core::units::Dip;
use xui_core::widget::HasText;

use super::{
    go_to_first_use, menu_find, menu_first_use, new_document, open_path, symbol_menu,
    toggle_breakpoint,
};
use crate::app::{Msg, Notepad};

/// Keeps the app loop apart from the notepad under test.
struct Idle;

impl App for Idle {
    type Msg = Msg;
    fn update(&mut self, _msg: Msg, _ui: &mut Ui<Msg>) {}
}

fn with_notepad(check: impl FnOnce(&mut Notepad, &mut Ui<Msg>) + 'static) {
    let mut check = Some(check);
    run_app(
        Rc::new(OffscreenBackend::new()),
        PlatformSpec::new("notepad").size(Dip(900.0), Dip(640.0)),
        move |ui| {
            let mut notepad = crate::ui::build(ui).expect("widgets");
            (check.take().expect("run once"))(&mut notepad, ui);
            Idle
        },
    )
    .expect("run_app");
}

#[test]
fn a_breakpoint_toggles_on_and_off() {
    with_notepad(|app, _ui| {
        toggle_breakpoint(app, 3);
        toggle_breakpoint(app, 1);
        assert_eq!(app.breakpoints, [3, 1]);
        toggle_breakpoint(app, 3);
        assert_eq!(app.breakpoints, [1]);
    });
}

#[test]
fn a_new_document_has_no_breakpoints() {
    with_notepad(|app, ui| {
        toggle_breakpoint(app, 0);
        new_document(app, ui);
        assert!(app.breakpoints.is_empty());
    });
}

#[test]
fn an_opened_file_has_no_breakpoints() {
    with_notepad(|app, ui| {
        toggle_breakpoint(app, 0);
        let name = concat!(env!("CARGO_PKG_NAME"), "-breakpoints.txt");
        let path = std::env::temp_dir().join(format!("{}-{name}", std::process::id()));
        std::fs::write(&path, "one\ntwo\n").expect("written");
        open_path(app, ui, path.clone());
        std::fs::remove_file(&path).expect("removed");
        assert_eq!(app.editor.text(), "one\ntwo\n");
        assert!(app.breakpoints.is_empty());
    });
}

/// A symbol as a click reports it; the commands only read its name.
fn symbol(name: &str) -> Symbol {
    Symbol {
        text: name.to_owned(),
        start: 0,
        end: name.chars().count(),
        line: 0,
        col: 0,
    }
}

#[test]
fn going_to_the_first_use_selects_it() {
    with_notepad(|app, ui| {
        app.editor.set_text("let foo = 1;\nfoo + foo\n");
        app.editor.set_caret(17);
        go_to_first_use(app, ui, &symbol("foo"));
        assert_eq!(app.editor.selection(), Some((4, 7)));
    });
}

#[test]
fn the_first_use_is_a_whole_word() {
    with_notepad(|app, ui| {
        app.editor.set_text("foobar _foo foo2 foo");
        go_to_first_use(app, ui, &symbol("foo"));
        assert_eq!(app.editor.selection(), Some((17, 20)));
    });
}

#[test]
fn the_first_use_is_counted_in_chars() {
    with_notepad(|app, ui| {
        app.editor.set_text("é → été\nété");
        go_to_first_use(app, ui, &symbol("été"));
        assert_eq!(app.editor.selection(), Some((4, 7)));
    });
}

#[test]
fn a_right_click_opens_the_menu_and_its_commands_use_the_symbol() {
    with_notepad(|app, ui| {
        app.editor.set_text("one two two");
        symbol_menu(app, ui, symbol("two"), Point::new(10, 10));
        assert!(app.symbol_menu.is_open());
        menu_first_use(app, ui);
        assert_eq!(app.editor.selection(), Some((4, 7)));
    });
}

#[test]
fn finding_a_symbol_opens_the_bar_with_a_literal_query() {
    with_notepad(|app, ui| {
        app.editor.set_text("one two two");
        app.search.regex = true;
        app.find_bar.regex.get().set_checked(true);
        symbol_menu(app, ui, symbol("two"), Point::new(10, 10));
        menu_find(app, ui);
        assert!(app.find_open.get());
        assert_eq!(app.search.query_text, "two");
        assert_eq!(app.find_bar.query.get().text(), "two");
        assert!(!app.search.regex);
        assert!(!app.find_bar.regex.get().is_checked());
    });
}

#[test]
fn symbol_commands_are_ignored_while_a_dialog_is_open() {
    with_notepad(|app, ui| {
        app.editor.set_text("one two");
        app.menu_symbol = Some(symbol("two"));
        app.dialog_open.set(true);
        go_to_first_use(app, ui, &symbol("two"));
        symbol_menu(app, ui, symbol("one"), Point::new(10, 10));
        menu_find(app, ui);
        assert_eq!(app.editor.selection(), None);
        assert!(!app.symbol_menu.is_open());
        assert!(!app.find_open.get());
        assert!(app.search.query_text.is_empty());
    });
}
