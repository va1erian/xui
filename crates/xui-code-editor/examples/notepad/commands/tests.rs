#![forbid(unsafe_code)]

//! The breakpoint commands, on the notepad's real widgets.

use std::rc::Rc;

use xui_canvas::OffscreenBackend;
use xui_core::app::{App, Ui, run_app};
use xui_core::backend::PlatformSpec;
use xui_core::units::Dip;

use super::{new_document, open_path, toggle_breakpoint};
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
