#![forbid(unsafe_code)]

//! Clicks on a symbol, from injected mouse events to the app's `update`.

use std::cell::{OnceCell, RefCell};
use std::rc::{Rc, Weak};

use xui_canvas::snapshot::{Snapshot, Stage, render_with};
use xui_core::backend::Event;
use xui_core::geometry::{Point, Rect};
use xui_core::message::{Modifiers, MouseButton};
use xui_core::units::Dip;
use xui_core::{App, Ui};

use crate::metrics::Viewport;
use crate::{Completion, CompletionItem, CompletionKind, Editor, Symbol, events};

pub(super) const CTRL: Modifiers = Modifiers {
    ctrl: true,
    ..Modifiers::NONE
};
const LEFT: MouseButton = MouseButton::Left;
const RIGHT: MouseButton = MouseButton::Right;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Msg {
    Ctrl(Symbol),
    Right(Symbol, Point),
}

/// The app records what the editor reports.
struct Recorder(Rc<RefCell<Vec<Msg>>>);

impl App for Recorder {
    type Msg = Msg;
    fn update(&mut self, msg: Msg, _ui: &mut Ui<Msg>) {
        self.0.borrow_mut().push(msg);
    }
}

pub(super) struct Fixture {
    pub(super) editor: Rc<Editor<Msg>>,
    messages: Rc<RefCell<Vec<Msg>>>,
}

impl Fixture {
    pub(super) fn viewport(&self, stage: &Stage<'_, Msg>) -> Viewport {
        events::viewport(stage.ui(), self.editor.id(), &self.editor.state.borrow())
    }

    /// The middle of the cell at `row` and `col` of the visible grid.
    pub(super) fn cell(&self, stage: &Stage<'_, Msg>, row: i32, col: i32) -> Point {
        let layout = self.viewport(stage);
        let (advance, height) = (layout.metrics.advance, layout.metrics.line_height);
        Point::new(
            layout.text.left + col * advance + advance / 2,
            layout.text.top + row * height + height / 2,
        )
    }

    /// The char range drawn as a link.
    pub(super) fn link(&self, stage: &Stage<'_, Msg>) -> Option<(usize, usize)> {
        let state = self.editor.state.borrow();
        events::link_range(&state, &self.viewport(stage), stage.dpi())
    }

    fn take(&self) -> Vec<Msg> {
        self.messages.take()
    }
}

pub(super) fn down(stage: &Stage<'_, Msg>, at: Point, button: MouseButton, modifiers: Modifiers) {
    stage.inject(Event::MouseDown {
        x: at.x,
        y: at.y,
        button,
        modifiers,
    });
}

pub(super) fn up(stage: &Stage<'_, Msg>, at: Point, button: MouseButton, modifiers: Modifiers) {
    stage.inject(Event::MouseUp {
        x: at.x,
        y: at.y,
        button,
        modifiers,
    });
}

pub(super) fn click(stage: &Stage<'_, Msg>, at: Point, button: MouseButton, modifiers: Modifiers) {
    down(stage, at, button, modifiers);
    up(stage, at, button, modifiers);
}

fn double(stage: &Stage<'_, Msg>, at: Point, button: MouseButton, modifiers: Modifiers) {
    click(stage, at, button, modifiers);
    stage.inject(Event::MouseDoubleClick {
        x: at.x,
        y: at.y,
        button,
        modifiers,
    });
    up(stage, at, button, modifiers);
}

fn symbol(text: &str, start: usize, line: usize, col: usize) -> Symbol {
    Symbol {
        text: text.to_owned(),
        start,
        end: start + text.chars().count(),
        line,
        col,
    }
}

/// Runs `check` on a 300x200 editor over `text`, set up by `configure`.
pub(super) fn with_editor(
    text: &str,
    configure: impl FnOnce(Editor<Msg>, Rc<OnceCell<Weak<Editor<Msg>>>>) -> Editor<Msg> + 'static,
    check: impl FnOnce(&Stage<'_, Msg>, &Fixture) + 'static,
) {
    let text = text.to_owned();
    let messages = Rc::new(RefCell::new(Vec::new()));
    let built: Rc<OnceCell<Fixture>> = Rc::new(OnceCell::new());
    let out = Rc::clone(&built);
    render_with(
        Snapshot::new(Dip(300.0), Dip(200.0)),
        move |ui| {
            let slot = Rc::new(OnceCell::new());
            let editor = Editor::new(ui, Rect::new(0, 0, 300, 200))?;
            let editor = Rc::new(configure(editor, Rc::clone(&slot)));
            let _ = slot.set(Rc::downgrade(&editor));
            editor.set_text(&text);
            let _ = out.set(Fixture {
                editor,
                messages: Rc::clone(&messages),
            });
            Ok(Recorder(messages))
        },
        move |stage| check(stage, built.get().expect("built")),
    )
    .expect("render");
}

/// An editor that reports both kinds of click.
pub(super) fn with_mapped(text: &str, check: impl FnOnce(&Stage<'_, Msg>, &Fixture) + 'static) {
    with_editor(
        text,
        |editor, _| {
            editor
                .on_symbol_ctrl_click(|symbol| Some(Msg::Ctrl(symbol)))
                .on_symbol_right_click(|symbol, at| Some(Msg::Right(symbol, at)))
        },
        check,
    );
}

#[test]
fn a_ctrl_click_reports_the_symbol_and_starts_no_drag() {
    with_mapped("let a = 1;\nh\u{e9} = total;", |stage, fixture| {
        fixture.editor.select(1, 3);
        let at = fixture.cell(stage, 1, 9);
        down(stage, at, LEFT, CTRL);
        let away = fixture.cell(stage, 0, 0);
        stage.hover(away.x, away.y);
        up(stage, away, LEFT, CTRL);

        assert_eq!(fixture.take(), [Msg::Ctrl(symbol("total", 16, 1, 5))]);
        assert_eq!(fixture.editor.selection(), Some((1, 3)));
        assert!(fixture.editor.state.borrow().focused);
    });
}

#[test]
fn a_right_click_reports_the_symbol_and_the_pointer() {
    with_mapped("one two", |stage, fixture| {
        fixture.editor.select(0, 3);
        let at = fixture.cell(stage, 0, 4);
        click(stage, at, RIGHT, Modifiers::NONE);

        assert_eq!(fixture.take(), [Msg::Right(symbol("two", 4, 0, 4), at)]);
        assert_eq!(fixture.editor.selection(), Some((0, 3)));
        assert!(fixture.editor.state.borrow().focused);
    });
}

#[test]
fn both_presses_of_a_double_click_are_reported() {
    with_mapped("one two", |stage, fixture| {
        let at = fixture.cell(stage, 0, 5);
        double(stage, at, LEFT, CTRL);
        double(stage, at, RIGHT, Modifiers::NONE);

        let two = symbol("two", 4, 0, 4);
        let (ctrl, right) = (Msg::Ctrl(two.clone()), Msg::Right(two, at));
        assert_eq!(fixture.take(), [ctrl.clone(), ctrl, right.clone(), right]);
        assert_eq!(fixture.editor.selection(), None, "no word selection");
        assert_eq!(fixture.editor.caret(), 0);
    });
}

#[test]
fn off_a_symbol_a_ctrl_click_is_ordinary_and_a_right_click_silent() {
    with_mapped("ab + 12", |stage, fixture| {
        // Punctuation, a number, past the end of the line, below the text.
        for (row, col, caret) in [(0, 3, 3), (0, 5, 5), (0, 9, 7), (3, 0, 0)] {
            fixture.editor.set_caret(1);
            let at = fixture.cell(stage, row, col);
            click(stage, at, RIGHT, Modifiers::NONE);
            assert_eq!(fixture.editor.caret(), 1, "right click at {row}, {col}");
            click(stage, at, LEFT, CTRL);
            assert_eq!(fixture.editor.caret(), caret, "ctrl click at {row}, {col}");
        }
        let gutter = Point::new(4, fixture.cell(stage, 0, 0).y);
        click(stage, gutter, RIGHT, Modifiers::NONE);
        click(stage, gutter, LEFT, CTRL);
        assert_eq!(fixture.take(), []);
    });
}

#[test]
fn ctrl_with_shift_or_alt_is_an_ordinary_click() {
    with_mapped("one two", |stage, fixture| {
        let at = fixture.cell(stage, 0, 5);
        let shift = Modifiers {
            shift: true,
            ..CTRL
        };
        click(stage, at, LEFT, shift);
        assert_eq!(fixture.editor.selection(), Some((0, 5)));
        click(stage, at, LEFT, Modifiers { alt: true, ..CTRL });
        assert_eq!(fixture.take(), []);
    });
}

#[test]
fn a_view_scrolled_both_ways_reports_the_symbol_drawn_there() {
    let line = format!("{} target", "x".repeat(100));
    let text = vec![line; 50].join("\n");
    with_mapped(&text, |stage, fixture| {
        fixture.editor.goto(40, 107);
        let view = fixture.editor.state.borrow().view;
        assert!(view.first_line > 0 && view.first_col > 0, "scrolled");
        let row = (40 - view.first_line) as i32;
        let col = (103 - view.first_col) as i32;
        click(stage, fixture.cell(stage, row, col), LEFT, CTRL);

        // 100 x, a space, "target" and a line break: 108 chars a line.
        let start = 40 * 108 + 101;
        assert_eq!(
            fixture.take(),
            [Msg::Ctrl(symbol("target", start, 40, 101))]
        );
    });
}

#[test]
fn a_press_on_a_scrollbar_is_not_on_the_text_under_it() {
    let text = vec!["x".repeat(200); 50].join("\n");
    with_mapped(&text, |stage, fixture| {
        let layout = fixture.viewport(stage);
        let (v, h) = (layout.vbar.expect("vbar"), layout.hbar.expect("hbar"));
        for at in [
            Point::new(v.left + 2, 20),
            Point::new(h.left + 20, h.top + 2),
        ] {
            click(stage, at, RIGHT, Modifiers::NONE);
            click(stage, at, LEFT, CTRL);
        }
        assert_eq!(fixture.take(), []);
    });
}

#[test]
fn the_mapper_may_use_the_editor() {
    let configure = |editor: Editor<Msg>, slot: Rc<OnceCell<Weak<Editor<Msg>>>>| {
        let other = Rc::clone(&slot);
        let select = |slot: &OnceCell<Weak<Editor<Msg>>>, symbol: &Symbol| {
            let editor = slot.get().and_then(Weak::upgrade).expect("alive");
            editor.select(symbol.start, symbol.end);
        };
        editor
            .on_symbol_ctrl_click(move |symbol| {
                select(&slot, &symbol);
                None
            })
            .on_symbol_right_click(move |symbol, _| {
                select(&other, &symbol);
                None
            })
    };
    with_editor("one two", configure, |stage, fixture| {
        let at = fixture.cell(stage, 0, 4);
        down(stage, at, LEFT, CTRL);
        stage.hover(at.x + 100, at.y);
        up(stage, at, LEFT, CTRL);
        assert_eq!(fixture.editor.selection(), Some((4, 7)), "no drag after it");

        let at = fixture.cell(stage, 0, 0);
        click(stage, at, RIGHT, Modifiers::NONE);
        assert_eq!(fixture.editor.selection(), Some((0, 3)));
        assert_eq!(fixture.take(), [], "`None` raises nothing");
    });
}

#[test]
fn without_a_mapper_nothing_changes() {
    with_editor(
        "one two",
        |editor, _| editor,
        |stage, fixture| {
            let at = fixture.cell(stage, 0, 5);
            click(stage, at, RIGHT, Modifiers::NONE);
            assert_eq!(fixture.editor.caret(), 0);
            click(stage, at, LEFT, CTRL);
            assert_eq!(fixture.editor.caret(), 5);
        },
    );
}

#[test]
fn the_completion_popup_covers_the_text_under_it() {
    let configure = |editor: Editor<Msg>, _| {
        editor
            .on_symbol_ctrl_click(|symbol| Some(Msg::Ctrl(symbol)))
            .on_symbol_right_click(|symbol, at| Some(Msg::Right(symbol, at)))
            .with_completer(|_: &str, _: usize| {
                Some(Completion {
                    start: 0,
                    items: vec![CompletionItem::new("print", CompletionKind::Function)],
                })
            })
    };
    with_editor("p\nunder\nunder", configure, |stage, fixture| {
        fixture.editor.set_caret(1);
        assert!(fixture.editor.trigger_completion());
        click(stage, fixture.cell(stage, 1, 2), RIGHT, Modifiers::NONE);
        assert_eq!(fixture.take(), []);
        assert!(fixture.editor.is_completing(), "still open");

        stage.inject(Event::MouseMove {
            x: fixture.cell(stage, 1, 2).x,
            y: fixture.cell(stage, 1, 2).y,
            modifiers: CTRL,
        });
        assert_eq!(fixture.link(stage), None, "covered");
        click(stage, fixture.cell(stage, 1, 2), LEFT, CTRL);
        assert_eq!(fixture.take(), [], "the popup took it");
        assert_eq!(fixture.editor.text(), "print\nunder\nunder");

        fixture.editor.set_text("p\nunder\nunder");
        fixture.editor.set_caret(1);
        assert!(fixture.editor.trigger_completion());

        let at = fixture.cell(stage, 0, 0);
        click(stage, at, RIGHT, Modifiers::NONE);
        assert_eq!(fixture.take(), [Msg::Right(symbol("p", 0, 0, 0), at)]);
        assert!(!fixture.editor.is_completing(), "closed by the press");
    });
}
