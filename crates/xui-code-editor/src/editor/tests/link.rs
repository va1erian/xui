#![forbid(unsafe_code)]

//! The underline under the symbol a Ctrl+click would report, read back from
//! the pixels.

use xui_canvas::snapshot::Stage;
use xui_core::backend::{Cursor, Event};
use xui_core::geometry::{Point, Rect};
use xui_core::message::{Key, Modifiers, MouseButton};
use xui_core::{Color, Theme};

use super::symbols::{CTRL, Fixture, Msg, click, down, up, with_editor, with_mapped};
use crate::events;
use crate::state::Effect;
use crate::theme::EditorTheme;

fn hover(stage: &Stage<'_, Msg>, at: Point, modifiers: Modifiers) {
    stage.inject(Event::MouseMove {
        x: at.x,
        y: at.y,
        modifiers,
    });
}

fn control(stage: &Stage<'_, Msg>, pressed: bool) {
    // The modifiers as they were before the key, as a backend may report them.
    let (key, modifiers) = if pressed {
        (Key::CONTROL, Modifiers::NONE)
    } else {
        (Key::CONTROL, CTRL)
    };
    stage.inject(if pressed {
        Event::KeyDown {
            key,
            modifiers,
            repeat: 1,
            system: false,
        }
    } else {
        Event::KeyUp {
            key,
            modifiers,
            system: false,
        }
    });
}

/// The columns of visible line `row` with an underline.
fn underlined(stage: &Stage<'_, Msg>, fixture: &Fixture, row: i32) -> Vec<i32> {
    let layout = fixture.viewport(stage);
    let link = EditorTheme::from_theme(Theme::light()).link;
    let image = stage.ui().capture().expect("captured");
    let y = layout.text.top + (row + 1) * layout.metrics.line_height - 2;
    (0..12)
        .filter(|&col| {
            let x = fixture.cell(stage, row, col).x;
            let pixel = image.pixel(x as u32, y as u32).expect("inside");
            Color::rgb(pixel[0], pixel[1], pixel[2]) == link
        })
        .collect()
}

const NONE: [i32; 0] = [];

#[test]
fn hovering_with_ctrl_underlines_the_symbol() {
    with_mapped("one two + 3\nfour", |stage, fixture| {
        hover(stage, fixture.cell(stage, 0, 5), Modifiers::NONE);
        assert_eq!(underlined(stage, fixture, 0), NONE, "without Ctrl");
        hover(stage, fixture.cell(stage, 0, 5), CTRL);
        assert_eq!(underlined(stage, fixture, 0), [4, 5, 6]);
        assert_eq!(underlined(stage, fixture, 1), NONE);
        hover(stage, fixture.cell(stage, 1, 0), CTRL);
        assert_eq!(underlined(stage, fixture, 0), NONE);
        assert_eq!(underlined(stage, fixture, 1), [0, 1, 2, 3]);
        hover(stage, fixture.cell(stage, 0, 8), CTRL);
        assert_eq!(underlined(stage, fixture, 1), NONE, "on punctuation");
    });
}

#[test]
fn the_ctrl_key_alone_shows_and_hides_the_underline() {
    with_mapped("one two", |stage, fixture| {
        fixture.editor.focus();
        hover(stage, fixture.cell(stage, 0, 0), Modifiers::NONE);
        control(stage, true);
        assert_eq!(underlined(stage, fixture, 0), [0, 1, 2]);
        control(stage, false);
        assert_eq!(underlined(stage, fixture, 0), NONE);
    });
}

#[test]
fn leaving_the_editor_or_losing_the_focus_hides_the_underline() {
    with_mapped("one two", |stage, fixture| {
        for event in [Event::MouseLeave, Event::KillFocus] {
            hover(stage, fixture.cell(stage, 0, 0), CTRL);
            assert_eq!(underlined(stage, fixture, 0), [0, 1, 2]);
            // To the mapper directly: the backend sends these on its own terms.
            let mut state = fixture.editor.state.borrow_mut();
            events::handle(&mut state, stage.ui(), fixture.editor.id(), &event);
            assert_eq!(state.effects, [Effect::Cursor(Cursor::Text)]);
            state.effects.clear();
            drop(state);
            stage.ui().invalidate(fixture.editor.id());
            assert_eq!(underlined(stage, fixture, 0), NONE, "{event:?}");
        }
    });
}

#[test]
fn leaving_or_deactivating_the_window_hides_the_underline() {
    with_mapped("one two", |stage, fixture| {
        fixture.editor.focus();
        let lost = Event::Activate {
            active: false,
            minimized: false,
        };
        for event in [Event::MouseLeave, lost] {
            hover(stage, fixture.cell(stage, 0, 0), CTRL);
            assert_eq!(underlined(stage, fixture, 0), [0, 1, 2]);
            stage.inject(event);
            assert_eq!(underlined(stage, fixture, 0), NONE, "{event:?}");
        }
        // Ctrl was released elsewhere: coming back does not bring it back.
        stage.inject(Event::Activate {
            active: true,
            minimized: false,
        });
        assert_eq!(underlined(stage, fixture, 0), NONE);
    });
}

#[test]
fn the_underline_follows_text_that_changes_under_the_pointer() {
    with_mapped("one two", |stage, fixture| {
        hover(stage, fixture.cell(stage, 0, 0), CTRL);
        fixture.editor.set_text("a");
        assert_eq!(underlined(stage, fixture, 0), [0]);
        fixture.editor.set_text("");
        assert_eq!(underlined(stage, fixture, 0), NONE);
    });
}

#[test]
fn a_drag_selection_shows_no_underline() {
    with_mapped("one two", |stage, fixture| {
        let at = fixture.cell(stage, 0, 0);
        down(stage, at, MouseButton::Left, Modifiers::NONE);
        hover(stage, fixture.cell(stage, 0, 5), CTRL);
        assert_eq!(underlined(stage, fixture, 0), NONE);
        up(stage, fixture.cell(stage, 0, 5), MouseButton::Left, CTRL);
        assert_eq!(underlined(stage, fixture, 0), [4, 5, 6]);
    });
}

#[test]
fn without_a_ctrl_click_mapper_nothing_is_underlined() {
    let right_only = |editor: crate::Editor<Msg>, _| editor.on_symbol_right_click(|_, _| None);
    with_editor("one two", right_only, |stage, fixture| {
        let at = fixture.cell(stage, 0, 0);
        hover(stage, at, CTRL);
        click(stage, at, MouseButton::Right, CTRL);
        assert_eq!(underlined(stage, fixture, 0), NONE);
    });
}

#[test]
fn holding_shift_or_alt_as_well_hides_the_underline() {
    with_mapped("one two", |stage, fixture| {
        fixture.editor.focus();
        for key in [Key::SHIFT, Key::MENU] {
            hover(stage, fixture.cell(stage, 0, 0), CTRL);
            stage.inject(Event::KeyDown {
                key,
                modifiers: CTRL,
                repeat: 1,
                system: false,
            });
            assert_eq!(underlined(stage, fixture, 0), NONE, "{key:?} down");
            stage.inject(Event::KeyUp {
                key,
                modifiers: CTRL,
                system: false,
            });
            assert_eq!(underlined(stage, fixture, 0), [0, 1, 2], "{key:?} up");
        }
    });
}

#[test]
fn releasing_ctrl_hides_a_link_the_app_scrolled_under_the_pointer() {
    with_mapped("  one", |stage, fixture| {
        fixture.editor.focus();
        hover(stage, fixture.cell(stage, 0, 0), CTRL);
        fixture.editor.set_text("one");
        assert_eq!(underlined(stage, fixture, 0), [0, 1, 2]);
        control(stage, false);
        assert_eq!(underlined(stage, fixture, 0), NONE);
    });
}

#[test]
fn a_scrollbar_drag_shows_no_underline() {
    let text = vec!["word"; 100].join("\n");
    with_mapped(&text, |stage, fixture| {
        let bar = fixture.viewport(stage).vbar.expect("vbar");
        down(
            stage,
            Point::new(bar.left + 2, bar.top + 2),
            MouseButton::Left,
            Modifiers::NONE,
        );
        hover(stage, fixture.cell(stage, 0, 1), CTRL);
        assert_eq!(underlined(stage, fixture, 0), NONE);
    });
}

#[test]
fn a_shortcut_pressed_with_ctrl_keeps_the_underline() {
    with_mapped("one two", |stage, fixture| {
        fixture.editor.focus();
        hover(stage, fixture.cell(stage, 0, 0), CTRL);
        stage.inject(Event::KeyDown {
            key: Key::A,
            modifiers: CTRL,
            repeat: 1,
            system: false,
        });
        assert_eq!(fixture.editor.selection(), Some((0, 7)), "handled");
        assert_eq!(underlined(stage, fixture, 0), [0, 1, 2]);
    });
}

#[test]
fn an_editor_shorter_than_a_line_draws_no_underline_outside_it() {
    with_mapped("one two", |stage, fixture| {
        let height = fixture.viewport(stage).metrics.line_height;
        let bounds = Rect::new(0, 0, 300, height / 2);
        fixture.editor.control.set_bounds(bounds);
        let x = fixture.cell(stage, 0, 0).x;
        hover(stage, Point::new(x, 2), CTRL);
        assert!(fixture.link(stage).is_some(), "over the symbol");
        assert_eq!(underlined(stage, fixture, 0), NONE);
    });
}
