#![forbid(unsafe_code)]

//! Tests of the widget: its node, painting, pointer mapping and highlighter.

mod commands;
mod drawn;
mod gutter;
mod link;
mod symbols;

use crate::markers::{Marker, MarkerKind};
use crate::options::Options;
use crate::state::EditorState;

use crate::platform::Clipboard;

#[test]
fn the_editor_node_takes_tab_itself() {
    let spec = super::node_spec(xui_core::geometry::Rect::new(0, 0, 10, 10));
    assert!(spec.tab_stop && spec.wants_tab);
}

#[test]
fn default_options_are_monospace_friendly() {
    let options = Options::default();
    assert_eq!(options.tab_width, 4);
    assert!(options.show_gutter);
}

#[test]
fn a_marker_can_be_attached_to_a_diagnostic_span() {
    let marker = Marker::new(4, 2, 9, MarkerKind::Error);
    assert!(marker.has_span());
}

#[test]
fn the_state_exposes_selection_over_the_buffer() {
    let state = EditorState::new("abc\ndef", Options::default(), Box::new(SafeClipboard));
    assert_eq!(state.buffer.line_count(), 2);
}

#[test]
fn the_widget_builds_and_paints_through_an_offscreen_backend() {
    use std::cell::RefCell;
    use std::rc::Rc;

    use xui_canvas::OffscreenBackend;
    use xui_core::backend::PlatformSpec;
    use xui_core::geometry::Rect;
    use xui_core::units::Dip;
    use xui_core::{App, Image, run_app};

    struct Empty;

    impl App for Empty {
        type Msg = ();
        fn update(&mut self, _msg: (), _ui: &mut xui_core::Ui<()>) {}
    }

    let backend = Rc::new(OffscreenBackend::new());
    let shot: Rc<RefCell<Option<Image>>> = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&shot);
    run_app(
        backend,
        PlatformSpec::new("editor").size(Dip(200.0), Dip(120.0)),
        move |ui| {
            let editor = crate::Editor::new(ui, Rect::new(0, 0, 200, 120)).expect("editor");
            editor.set_text("hello\nworld");
            *sink.borrow_mut() = ui.capture().ok();
            Empty
        },
    )
    .expect("run_app");

    let captured = shot.borrow();
    let image = captured.as_ref().expect("the editor painted something");
    assert!(image.width() > 0 && image.height() > 0);
}

/// A click lands on the line and column under it wherever the editor sits.
///
/// Mouse events arrive in node-local coordinates, so hit-testing must not
/// use the editor's rectangle relative to its parent: an editor offset
/// inside a panel (a code tab below its header) would map every click to
/// the wrong cell.
#[test]
fn a_click_inside_an_offset_editor_puts_the_caret_under_the_pointer() {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use xui_canvas::snapshot::{Snapshot, render_with};
    use xui_core::arrange::{Handle, LayoutExt, absolute, build, panel};
    use xui_core::units::Dip;
    use xui_core::{App, Color};

    use crate::metrics::{CELL_PROBE, Metrics};

    struct Empty;

    impl App for Empty {
        type Msg = ();
        fn update(&mut self, _msg: (), _ui: &mut xui_core::Ui<()>) {}
    }

    let text: String = (0..12)
        .map(|n| {
            format!(
                "line {n:02} xxxxxxxxxxxxxxxx
"
            )
        })
        .collect();
    let (line, col) = (4, 7);
    // The editor sits at (60, 50) inside a panel that sits at (30, 20).
    let panel_origin = (30, 20);
    let editor_origin = (60, 50);

    let editor: Rc<RefCell<Option<Rc<crate::Editor<()>>>>> = Rc::new(RefCell::new(None));
    let target = Rc::new(Cell::new((0, 0)));
    let expected = Rc::new(Cell::new(0));
    let result = Rc::new(Cell::new(usize::MAX));
    render_with(
        Snapshot::new(Dip(500.0), Dip(400.0)),
        {
            let editor = Rc::clone(&editor);
            let target = Rc::clone(&target);
            let expected = Rc::clone(&expected);
            let text = text.clone();
            move |ui| {
                // The offsets are what is tested, so both sit at exact
                // points (the snapshot runs at 96 DPI: a DIP is a pixel).
                let handle = Handle::new();
                ui.root(
                    absolute().child(
                        panel(
                            absolute().child(
                                build(|ui| crate::Editor::new(ui, Default::default()))
                                    .bind(&handle)
                                    .at(editor_origin.0, editor_origin.1, 340, 250),
                            ),
                        )
                        .at(panel_origin.0, panel_origin.1, 450, 360),
                    ),
                )?;
                let widget = handle.get();
                widget.set_text(&text);

                let options = crate::Options::default();
                let style = options.font.style(Color::rgb(0, 0, 0));
                let measured = ui.measure_text(CELL_PROBE, &style, ui.dpi());
                let metrics = Metrics::new(
                    measured,
                    widget.state.borrow().buffer.line_count(),
                    options.show_gutter,
                    ui.dpi(),
                );
                // The middle of the cell, in window coordinates.
                target.set((
                    panel_origin.0
                        + editor_origin.0
                        + metrics.gutter
                        + col as i32 * metrics.advance
                        + metrics.advance / 2,
                    panel_origin.1
                        + editor_origin.1
                        + line as i32 * metrics.line_height
                        + metrics.line_height / 2,
                ));
                expected.set(widget.state.borrow().buffer.line_start(line) + col);
                *editor.borrow_mut() = Some(widget);
                Ok(Empty)
            }
        },
        {
            let editor = Rc::clone(&editor);
            let target = Rc::clone(&target);
            let result = Rc::clone(&result);
            move |stage| {
                let (x, y) = target.get();
                stage.click(x, y);
                result.set(editor.borrow().as_ref().expect("editor").caret());
            }
        },
    )
    .expect("render");
    assert_eq!(result.get(), expected.get());
}

#[cfg(feature = "rhai-syntax")]
#[test]
fn switching_the_highlighter_on_a_live_editor_relexes_the_whole_buffer() {
    use std::cell::RefCell;
    use std::rc::Rc;

    use xui_canvas::OffscreenBackend;
    use xui_core::backend::PlatformSpec;
    use xui_core::geometry::Rect;
    use xui_core::units::Dip;
    use xui_core::{App, Image, run_app};

    struct Empty;

    impl App for Empty {
        type Msg = ();
        fn update(&mut self, _msg: (), _ui: &mut xui_core::Ui<()>) {}
    }

    let shots: Rc<RefCell<Vec<Image>>> = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&shots);
    run_app(
        Rc::new(OffscreenBackend::new()),
        PlatformSpec::new("switch").size(Dip(300.0), Dip(200.0)),
        move |ui| {
            let editor = crate::Editor::new(ui, Rect::new(0, 0, 300, 200)).expect("editor");
            editor.set_text("let x = 1;\nlet y = 2;\n");
            if let Ok(image) = ui.capture() {
                sink.borrow_mut().push(image);
            }
            editor.set_highlighter(crate::RhaiHighlighter);
            if let Ok(image) = ui.capture() {
                sink.borrow_mut().push(image);
            }
            Empty
        },
    )
    .expect("run_app");

    let shots = shots.borrow();
    assert_eq!(shots.len(), 2);
    assert_ne!(
        shots[0], shots[1],
        "the plain and Rhai renders differ, so the whole buffer was re-lexed"
    );
}

struct SafeClipboard;

impl Clipboard for SafeClipboard {
    fn text(&self) -> Option<String> {
        None
    }
    fn set_text(&self, _text: &str) {}
}
