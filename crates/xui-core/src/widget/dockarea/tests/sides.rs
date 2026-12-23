#![forbid(unsafe_code)]

//! What each side does alike, how long a docked panel is, and what a
//! designer's area leaves alone.

use super::support::{fixture, panel, two_panels};
use crate::arrange::{column, dock_panel, label};
use crate::backend::Event;
use crate::message::Key;
use crate::units::dip;
use crate::widget::{DockLength, DockSide};

#[test]
fn the_divider_of_every_side_follows_the_pointer() {
    for (side, by) in [
        (DockSide::Left, (40, 0)),
        (DockSide::Right, (-40, 0)),
        (DockSide::Top, (0, 40)),
        (DockSide::Bottom, (0, -40)),
    ] {
        let f = fixture(vec![panel("a").side(side).size(200, 150)]);
        let edge = f.area.shared.edges[side.index()];
        let across = |f: &super::support::Fixture| {
            let frame = f.bounds(f.frame("a"));
            if side.stacks_down() {
                frame.width()
            } else {
                frame.height()
            }
        };
        let (before, at) = (across(&f), f.bounds(edge));
        let from = (at.left + 2, at.top + 2);
        f.drag(edge, from, (from.0 + by.0, from.1 + by.1));
        assert_eq!(across(&f), before + 40, "{side:?}");
        assert_eq!(f.messages(), 1, "{side:?}");
    }
}

#[test]
fn the_divider_between_panels_side_by_side_moves_sideways() {
    let bottom = |key| panel(key).side(DockSide::Bottom);
    let f = fixture(vec![bottom("a"), bottom("b")]);
    let (gap, before) = (f.gap("a"), f.bounds(f.frame("a")).width());
    let at = f.bounds(gap);
    f.drag(gap, (at.left + 2, at.top + 5), (at.left + 62, at.top + 50));
    assert_eq!(f.bounds(f.frame("a")).width(), before + 60);
}

#[test]
fn a_panel_is_as_long_as_its_builder_says() {
    let lines = column().child(label("One")).child(label("Two"));
    let f = fixture(vec![
        dock_panel("fit", "Fit", lines).length(DockLength::Fit),
        panel("fixed").length(DockLength::Fixed(dip(120.0))),
        panel("rest"),
    ]);
    let height = |key| f.bounds(f.frame(key)).height();
    assert!((48..120).contains(&height("fit")), "{}", height("fit"));
    assert_eq!(height("fixed"), 120);
    assert_eq!(height("rest"), 600 - 10 - 120 - height("fit"));

    // Dragged, a fixed panel gets another length and the rest gives it.
    let (gap, rest) = (f.gap("fixed"), height("rest"));
    let at = f.bounds(gap);
    f.drag(gap, (50, at.top + 2), (50, at.top + 32));
    let fixed = f.panel_state("fixed").length;
    assert_eq!(fixed, DockLength::Fixed(dip(150.0)));
    assert_eq!(f.bounds(f.frame("rest")).height(), rest - 30);
}

#[test]
fn a_panel_built_closed_waits_for_the_app_to_open_it() {
    let f = fixture(vec![panel("a"), panel("b").closed()]);
    assert!(!f.area.is_open("b"));
    assert!(!f.visible(f.frame("b")));
    assert_eq!(f.bounds(f.frame("a")).height(), 600);
    f.area.set_open("b", true);
    assert!(f.visible(f.frame("b")));
}

#[test]
fn an_area_being_designed_ignores_input() {
    let f = two_panels();
    f.area
        .float("b", [dip(300.0), dip(100.0), dip(200.0), dip(240.0)]);
    let before = f.area.state();
    f.area.ui().set_design_mode(true);
    let edge = f.area.shared.edges[DockSide::Left.index()];
    f.drag(edge, (202, 300), (260, 300));
    f.drag(f.gap("a"), (100, 299), (100, 349));
    f.drag(f.frame("b"), (498, 220), (548, 260));
    f.drag(f.caption("a"), (50, 10), (400, 300));
    f.key(f.caption("a"), Key::RETURN);
    assert_eq!(f.area.state(), before);
    assert_eq!(f.messages(), 0);
}

#[test]
fn the_close_button_lights_up_under_the_pointer_only() {
    let f = two_panels();
    let caption = f.caption("a");
    let look = || {
        f.backend.render(caption);
        f.backend.ops(caption)
    };
    let plain = look();
    f.move_to(caption, (190, 10));
    assert_ne!(look(), plain);
    f.move_to(caption, (50, 10));
    assert_eq!(look(), plain);
    f.move_to(caption, (190, 10));
    f.send(caption, Event::MouseLeave);
    assert_eq!(look(), plain);
}
