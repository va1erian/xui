//! The wordpad's pickers, driven headlessly: arrowing keeps the keyboard on
//! the picker, a mouse pick hands it back to the text.
#![allow(dead_code)]

#[path = "../examples/wordpad/app.rs"]
mod app;
#[path = "../examples/wordpad/commands.rs"]
mod commands;
#[path = "../examples/wordpad/files.rs"]
mod files;
#[path = "../examples/wordpad/table.rs"]
mod table;
#[path = "../examples/wordpad/ui.rs"]
mod ui;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use xui_canvas::snapshot::{Snapshot, Stage, render_with};
use xui_core::Dip;
use xui_core::backend::{Event, WidgetId};
use xui_core::image::Image;
use xui_core::message::{Key, Modifiers};
use xui_rich_text::DocPos;
use xui_rich_text::edit::Command;
use xui_rich_text::model::{InlineImage, Wrap};

use app::{Msg, Wordpad};

/// The pickers' nodes and the editor's, read once the app is built.
#[derive(Clone, Copy)]
struct Nodes {
    pickers: [WidgetId; 3],
    editor: WidgetId,
}

fn picture() -> InlineImage {
    let pixels = vec![128; 16 * 16 * 4];
    InlineImage {
        image: Arc::new(Image::from_rgba(16, 16, pixels).expect("pixels")),
        size: (Dip(64.0), Dip(64.0)),
        wrap: Wrap::Inline,
        alt: "square".into(),
    }
}

fn drive(with_image: bool, step: impl Fn(&Stage<'_, Msg>, Nodes) + 'static) {
    let nodes = Rc::new(RefCell::new(None));
    let built = Rc::clone(&nodes);
    render_with(
        Snapshot::new(Dip(1100.0), Dip(720.0)),
        move |ui| {
            let app: Wordpad = ui::build(ui)?;
            app.editor.exec(Command::InsertText("Some text".into()));
            if with_image {
                // An inserted image is left selected, which enables Wrap.
                app.editor.exec(Command::InsertImage(picture()));
            } else {
                app.editor.exec(Command::SelectParagraph(DocPos::new(0, 0)));
            }
            *built.borrow_mut() = Some(Nodes {
                pickers: app.tools.picker_ids(),
                editor: ui.focus_holder().expect("the editor has the focus"),
            });
            Ok(app)
        },
        move |stage| {
            let nodes = nodes.borrow().expect("built");
            step(stage, nodes);
        },
    )
    .expect("render");
}

fn press(stage: &Stage<'_, Msg>, key: Key) {
    stage.inject(Event::KeyDown {
        key,
        modifiers: Modifiers::NONE,
        repeat: 1,
        system: false,
    });
}

/// Arrows down the picker twice from the keyboard.
fn arrow_twice(stage: &Stage<'_, Msg>, field: WidgetId, expected: [&str; 2]) {
    stage.ui().focus(field);
    for text in expected {
        press(stage, Key::DOWN);
        assert_eq!(stage.ui().focus_holder(), Some(field), "after {text}");
        assert_eq!(stage.ui().text(field), text);
    }
}

/// Opens the picker with the mouse and clicks its row `row`.
fn pick_with_the_mouse(stage: &Stage<'_, Msg>, field: WidgetId, row: i32) {
    let bounds = stage.ui().bounds(field);
    let x = bounds.left + 8;
    stage.click(x, bounds.top + bounds.height() / 2);
    stage.click(x, bounds.bottom + 24 * row + 12);
}

#[test]
fn arrowing_the_block_and_size_pickers_keeps_the_keyboard_there() {
    drive(false, |stage, nodes| {
        let [block, size, _] = nodes.pickers;
        arrow_twice(stage, block, ["Heading 1", "Heading 2"]);
        arrow_twice(stage, size, ["16", "18"]);
    });
}

#[test]
fn arrowing_the_wrap_picker_keeps_the_keyboard_there() {
    drive(true, |stage, nodes| {
        arrow_twice(stage, nodes.pickers[2], ["Float left", "Float right"]);
    });
}

#[test]
fn arrowing_an_open_picker_keeps_its_list_open() {
    drive(false, |stage, nodes| {
        let field = nodes.pickers[0];
        stage.ui().focus(field);
        press(stage, Key::RETURN);
        // An open list holds the focus itself.
        let list = stage.ui().focus_holder().expect("the open list");
        assert!(list != field && list != nodes.editor);
        for text in ["Heading 1", "Heading 2"] {
            press(stage, Key::DOWN);
            assert_eq!(stage.ui().text(field), text);
            assert_eq!(stage.ui().focus_holder(), Some(list), "after {text}");
        }
    });
}

#[test]
fn a_mouse_pick_returns_the_keyboard_to_the_text() {
    drive(false, |stage, nodes| {
        let [block, size, _] = nodes.pickers;
        for (field, row, text) in [(block, 2, "Heading 2"), (size, 4, "18")] {
            pick_with_the_mouse(stage, field, row);
            assert_eq!(stage.ui().text(field), text);
            assert_eq!(stage.ui().focus_holder(), Some(nodes.editor), "{text}");
        }
    });
}

#[test]
fn a_mouse_wrap_pick_returns_the_keyboard_to_the_text() {
    drive(true, |stage, nodes| {
        pick_with_the_mouse(stage, nodes.pickers[2], 2);
        assert_eq!(stage.ui().text(nodes.pickers[2]), "Float right");
        assert_eq!(stage.ui().focus_holder(), Some(nodes.editor));
    });
}
