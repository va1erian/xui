#![forbid(unsafe_code)]

//! Gutter clicks, from injected mouse events to the app's `update`.

use std::cell::{OnceCell, RefCell};
use std::rc::{Rc, Weak};

use xui_canvas::snapshot::{Snapshot, Stage, render_with};
use xui_core::backend::Event;
use xui_core::geometry::Rect;
use xui_core::message::{Modifiers, MouseButton};
use xui_core::units::Dip;
use xui_core::{App, Color, Ui};

use crate::Editor;
use crate::markers::{Marker, MarkerKind};
use crate::metrics::{CELL_PROBE, Metrics};

/// The app records the lines the editor reports.
struct Lines(Rc<RefCell<Vec<usize>>>);

impl App for Lines {
    type Msg = usize;
    fn update(&mut self, line: usize, _ui: &mut Ui<usize>) {
        self.0.borrow_mut().push(line);
    }
}

/// An editor under test, its line height and what reached `update`.
#[derive(Clone)]
pub(super) struct Fixture {
    pub(super) editor: Rc<Editor<usize>>,
    pub(super) line_height: i32,
    lines: Rc<RefCell<Vec<usize>>>,
}

impl Fixture {
    /// The window y of the middle of the `row`th visible line.
    pub(super) fn y(&self, row: i32) -> i32 {
        row * self.line_height + self.line_height / 2
    }

    /// Clicks the gutter beside the `row`th visible line.
    pub(super) fn click_gutter(&self, stage: &Stage<'_, usize>, row: i32) {
        stage.click(4, self.y(row));
    }

    pub(super) fn reported(&self) -> Vec<usize> {
        self.lines.borrow().clone()
    }

    fn markers(&self) -> Vec<Marker> {
        self.editor.state.borrow().markers.clone()
    }
}

/// Runs `check` on a 300x200 editor over `count` lines. With `mapped`, the
/// mapper marks the clicked line from inside the call and raises it.
pub(super) fn with_editor(
    count: usize,
    mapped: bool,
    check: impl FnOnce(&Stage<'_, usize>, &Fixture) + 'static,
) {
    let lines = Rc::new(RefCell::new(Vec::new()));
    let built: Rc<OnceCell<Fixture>> = Rc::new(OnceCell::new());
    let out = Rc::clone(&built);
    render_with(
        Snapshot::new(Dip(300.0), Dip(200.0)),
        move |ui| {
            let slot: Rc<OnceCell<Weak<Editor<usize>>>> = Rc::new(OnceCell::new());
            let mut editor = Editor::new(ui, Rect::new(0, 0, 300, 200))?;
            if mapped {
                let slot = Rc::clone(&slot);
                editor = editor.on_gutter_click(move |line| {
                    if let Some(editor) = slot.get().and_then(Weak::upgrade) {
                        let marker = Marker::line(line, MarkerKind::Breakpoint);
                        editor.set_markers(vec![marker]);
                    }
                    Some(line)
                });
            }
            let editor = Rc::new(editor);
            let _ = slot.set(Rc::downgrade(&editor));
            let text: Vec<String> = (0..count).map(|n| format!("line {n}")).collect();
            editor.set_text(&text.join("\n"));

            let options = crate::Options::default();
            let style = options.font.style(Color::rgb(0, 0, 0));
            let measured = ui.measure_text(CELL_PROBE, &style, ui.dpi());
            let metrics = Metrics::new(measured, count, options.show_gutter, ui.dpi());
            let _ = out.set(Fixture {
                editor,
                line_height: metrics.line_height,
                lines: Rc::clone(&lines),
            });
            Ok(Lines(lines))
        },
        move |stage| check(stage, built.get().expect("built")),
    )
    .expect("render");
}

#[test]
fn a_gutter_click_reports_its_line_and_keeps_the_selection() {
    with_editor(5, true, |stage, fixture| {
        fixture.editor.select(2, 4);
        let (x, y) = (4, fixture.y(2));
        let (button, modifiers) = (MouseButton::Left, Modifiers::NONE);
        stage.inject(Event::MouseDown {
            x,
            y,
            button,
            modifiers,
        });
        stage.hover(100, fixture.y(3));

        assert_eq!(fixture.editor.selection(), Some((2, 4)), "no drag");
        assert_eq!(fixture.editor.caret(), 4);
        stage.inject(Event::MouseUp {
            x,
            y,
            button,
            modifiers,
        });
        assert_eq!(fixture.reported(), [2]);
        assert!(fixture.editor.state.borrow().focused);
        let marker = Marker::line(2, MarkerKind::Breakpoint);
        assert_eq!(fixture.markers(), [marker], "set from inside the mapper");
    });
}

#[test]
fn a_scrolled_view_reports_the_buffer_line() {
    with_editor(100, true, |stage, fixture| {
        fixture.editor.goto(60, 0);
        let first = fixture.editor.state.borrow().view.first_line;
        assert!(first > 0, "the view scrolled");
        fixture.click_gutter(stage, 1);

        assert_eq!(fixture.reported(), [first + 1]);
        assert_eq!(fixture.editor.caret_line_col(), (60, 0));
    });
}

#[test]
fn a_click_below_the_last_line_reports_nothing() {
    with_editor(3, true, |stage, fixture| {
        fixture.editor.set_caret(2);
        fixture.click_gutter(stage, 3);
        fixture.click_gutter(stage, 6);

        assert!(fixture.reported().is_empty());
        assert!(fixture.markers().is_empty());
        assert_eq!(fixture.editor.caret(), 2);
    });
}

#[test]
fn both_presses_of_a_double_click_are_reported() {
    with_editor(5, true, |stage, fixture| {
        let (x, y) = (4, fixture.y(1));
        let (button, modifiers) = (MouseButton::Left, Modifiers::NONE);
        fixture.click_gutter(stage, 1);
        stage.inject(Event::MouseDoubleClick {
            x,
            y,
            button,
            modifiers,
        });
        stage.inject(Event::MouseUp {
            x,
            y,
            button,
            modifiers,
        });

        assert_eq!(fixture.reported(), [1, 1]);
        assert_eq!(fixture.editor.selection(), None, "no word selection");
        assert_eq!(fixture.editor.caret(), 0);
    });
}

#[test]
fn without_a_mapper_a_gutter_click_places_the_caret() {
    with_editor(5, false, |stage, fixture| {
        fixture.click_gutter(stage, 2);

        assert!(fixture.reported().is_empty());
        assert_eq!(fixture.editor.caret_line_col(), (2, 0));
    });
}
