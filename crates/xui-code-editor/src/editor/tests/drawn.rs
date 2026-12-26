#![forbid(unsafe_code)]

//! Presses land on the line the painter drew under the pointer, checked
//! against the pixels of a breakpoint dot.

use xui_canvas::snapshot::Stage;
use xui_core::backend::Event;
use xui_core::message::Modifiers;
use xui_core::units::Dip;
use xui_core::{Color, Theme};

use super::gutter::{Fixture, with_editor};
use crate::markers::{Marker, MarkerKind};
use crate::metrics::CELL_PROBE;
use crate::options::{FontConfig, Options};
use crate::theme::EditorTheme;

/// The editor's height in pixels.
const HEIGHT: i32 = 200;

/// Whether the breakpoint dot is drawn beside the `row`th visible line.
fn dot_at(stage: &Stage<'_, usize>, fixture: &Fixture, row: i32) -> bool {
    let colour = EditorTheme::from_theme(Theme::light()).breakpoint;
    let image = stage.ui().capture().expect("captured");
    let pixel = image.pixel(4, fixture.y(row) as u32).expect("inside");
    Color::rgb(pixel[0], pixel[1], pixel[2]) == colour
}

/// Whether the `row`th visible line is drawn as the zero-based `line`.
fn draws(stage: &Stage<'_, usize>, fixture: &Fixture, row: i32, line: usize) -> bool {
    let marker = Marker::line(line, MarkerKind::Breakpoint);
    fixture.editor.set_markers(vec![marker]);
    dot_at(stage, fixture, row)
}

/// The first line of a view scrolled to the end of `count` lines.
fn last_page(fixture: &Fixture, count: usize) -> usize {
    count - (HEIGHT / fixture.line_height) as usize
}

/// How a view gets left scrolled past the end.
#[derive(Clone, Copy)]
enum Stale {
    /// A smaller font, so more lines fit.
    SmallerFont,
    /// The buffer replaced by a much shorter one.
    ShorterText,
}

/// Scrolls to the end of 100 lines, then makes that offset too large, and
/// returns the fixture as it now measures and the line count.
fn scroll_past_the_end(
    stage: &Stage<'_, usize>,
    fixture: &Fixture,
    how: Stale,
) -> (Fixture, usize) {
    let mut now = fixture.clone();
    fixture.editor.goto(99, 0);
    match how {
        Stale::SmallerFont => {
            let options = Options {
                font: FontConfig {
                    size: Dip(8.0),
                    ..FontConfig::default()
                },
                ..Options::default()
            };
            let style = options.font.style(Color::rgb(0, 0, 0));
            let ui = stage.ui();
            now.line_height = ui.measure_text(CELL_PROBE, &style, ui.dpi()).height;
            fixture.editor.set_options(options);
            (now, 100)
        }
        Stale::ShorterText => {
            fixture.editor.select_all();
            let text: Vec<String> = (0..20).map(|n| format!("new {n}")).collect();
            assert!(fixture.editor.insert_text(&text.join("\n")));
            (now, 20)
        }
    }
}

#[test]
fn the_strip_under_the_last_drawn_line_reports_nothing() {
    with_editor(100, true, |stage, fixture| {
        let visible = HEIGHT / fixture.line_height;
        let y = visible * fixture.line_height + 1;
        assert!(y < HEIGHT, "there is a leftover strip");
        stage.click(4, y);

        assert_eq!(fixture.reported(), [0usize; 0]);
    });
}

fn a_stale_offset_gutter_click(how: Stale) {
    with_editor(100, true, move |stage, fixture| {
        let (fixture, count) = scroll_past_the_end(stage, fixture, how);
        fixture.click_gutter(stage, 2);

        assert_eq!(fixture.reported(), [last_page(&fixture, count) + 2]);
        assert!(
            dot_at(stage, &fixture, 2),
            "the reported line is drawn there"
        );
    });
}

#[test]
fn a_gutter_click_after_a_font_change_reports_the_drawn_line() {
    a_stale_offset_gutter_click(Stale::SmallerFont);
}

#[test]
fn a_gutter_click_after_the_text_shrinks_reports_the_drawn_line() {
    a_stale_offset_gutter_click(Stale::ShorterText);
}

#[test]
fn a_text_click_after_a_stale_offset_lands_on_the_drawn_line() {
    for how in [Stale::SmallerFont, Stale::ShorterText] {
        with_editor(100, false, move |stage, fixture| {
            let (fixture, count) = scroll_past_the_end(stage, fixture, how);
            let line = last_page(&fixture, count) + 2;
            assert!(draws(stage, &fixture, 2, line));
            stage.click(100, fixture.y(2));

            assert_eq!(fixture.editor.caret_line_col().0, line);
        });
    }
}

#[test]
fn the_wheel_scrolls_from_the_drawn_line_after_a_stale_offset() {
    with_editor(100, false, |stage, fixture| {
        let (fixture, count) = scroll_past_the_end(stage, fixture, Stale::SmallerFont);
        stage.inject(Event::MouseWheel {
            delta: 120,
            horizontal: false,
            x: 100,
            y: 50,
            modifiers: Modifiers::NONE,
        });

        assert!(draws(stage, &fixture, 0, last_page(&fixture, count) - 3));
    });
}

#[test]
fn the_corner_beside_the_horizontal_scrollbar_does_nothing_with_a_mapper() {
    with_editor(100, true, |stage, fixture| {
        let long = "x".repeat(200);
        fixture.editor.set_text(&vec![long; 100].join("\n"));
        stage.click(4, HEIGHT - 2);

        assert_eq!(fixture.reported(), [0usize; 0]);
        assert_eq!(fixture.editor.caret_line_col(), (0, 0));
        assert_eq!(fixture.editor.state.borrow().view.first_line, 0);
    });
}
