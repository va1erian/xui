#![forbid(unsafe_code)]

use super::support::{Fixture, fixture, panel, two_panels};
use crate::geometry::Rect;
use crate::units::dip;
use crate::widget::{DockLength, DockSide};

/// "a" floating at `(100, 100)`, 200 by 240.
fn floating() -> Fixture {
    let f = two_panels();
    f.area
        .float("a", [dip(100.0), dip(100.0), dip(200.0), dip(240.0)]);
    f
}

#[test]
fn dragging_the_right_border_widens_a_floating_panel() {
    let f = floating();
    f.drag(f.frame("a"), (298, 220), (348, 260));
    assert_eq!(f.bounds(f.frame("a")), Rect::new(100, 100, 350, 340));
    assert_eq!(f.messages(), 1);
    assert_eq!(f.backend.captured(), None);
}

#[test]
fn dragging_a_corner_resizes_both_ways() {
    let f = floating();
    f.drag(f.frame("a"), (298, 338), (328, 378));
    assert_eq!(f.bounds(f.frame("a")), Rect::new(100, 100, 330, 380));
}

#[test]
fn a_floating_panel_is_never_resized_below_its_minimum_or_past_the_area() {
    let f = floating();
    f.drag(f.frame("a"), (101, 101), (700, 500));
    assert_eq!(f.bounds(f.frame("a")), Rect::new(220, 276, 300, 340));
    f.drag(f.frame("a"), (298, 338), (2000, 2000));
    assert_eq!(f.bounds(f.frame("a")), Rect::new(220, 276, 800, 600));
}

#[test]
fn the_side_divider_resizes_the_side_and_raises_on_release() {
    let f = two_panels();
    let edge = f.area.shared.edges[DockSide::Left.index()];
    f.press(edge, (202, 300));
    f.move_to(edge, (232, 300));
    f.move_to(edge, (252, 300));
    assert_eq!(f.messages(), 0);
    f.release(edge, (252, 300));
    assert_eq!(f.bounds(f.frame("a")).width(), 250);
    assert_eq!(f.bounds(f.frame("b")).width(), 250);
    assert_eq!(f.area.state().extents[0], Some(dip(250.0)));
    assert_eq!(f.messages(), 1);
}

#[test]
fn the_side_divider_stops_at_the_least_side_and_the_least_middle() {
    let f = two_panels();
    let edge = f.area.shared.edges[DockSide::Left.index()];
    f.drag(edge, (202, 300), (-500, 300));
    assert_eq!(f.area.state().extents[0], Some(dip(48.0)));
    f.drag(edge, (50, 300), (2000, 300));
    assert_eq!(f.area.state().extents[0], Some(dip(715.0)));
    assert_eq!(f.bounds(f.area.shared.center.id()).width(), 80);
}

#[test]
fn the_divider_between_panels_moves_length_from_one_to_the_other() {
    let f = two_panels();
    f.drag(f.gap("a"), (100, 299), (100, 349));
    assert_eq!(f.bounds(f.frame("a")), Rect::new(0, 0, 200, 347));
    assert_eq!(f.bounds(f.frame("b")), Rect::new(0, 352, 200, 600));
    let DockLength::Fill(share) = f.panel_state("a").length else {
        panic!("it still shares the side");
    };
    assert!((share - 2.0 * 347.0 / 595.0).abs() < 0.001, "{share}");
    assert_eq!(f.messages(), 1);
}

#[test]
fn the_divider_between_panels_stops_at_their_minimums() {
    let f = two_panels();
    f.drag(f.gap("a"), (100, 299), (100, 2000));
    assert_eq!(f.bounds(f.frame("b")).height(), 48);
    let y = f.bounds(f.gap("a")).top + 2;
    f.drag(f.gap("a"), (100, y), (100, -2000));
    assert_eq!(f.bounds(f.frame("a")).height(), 48);
}

#[test]
fn a_side_in_use_keeps_its_width_when_a_wider_panel_joins_it() {
    let f = fixture(vec![
        panel("a").size(500, 200),
        panel("b").side(DockSide::Right),
    ]);
    f.area.dock("a", DockSide::Right, 0);
    assert_eq!(f.bounds(f.frame("a")).width(), 200);
    assert_eq!(f.bounds(f.frame("b")).width(), 200);
}

#[test]
fn a_panel_that_comes_back_to_its_side_finds_the_width_it_left() {
    let f = fixture(vec![panel("a")]);
    let edge = f.area.shared.edges[DockSide::Left.index()];
    f.drag(edge, (202, 300), (302, 300));
    f.drag(f.caption("a"), (50, 10), (400, 300));
    assert!(f.panel_state("a").floating);
    f.drag(f.caption("a"), (400, 300), (3, 300));
    assert_eq!(f.bounds(f.frame("a")).width(), 300);
    // An empty side it was not at takes the panel's own size.
    f.area.dock("a", DockSide::Right, 0);
    assert_eq!(f.bounds(f.frame("a")).width(), 200);
}

#[test]
fn a_tall_panel_across_the_bottom_starts_at_a_third_of_the_height() {
    let f = fixture(vec![panel("a").size(200, 500)]);
    f.area.dock("a", DockSide::Bottom, 0);
    assert_eq!(f.bounds(f.frame("a")).height(), 200);
}

#[test]
fn a_divider_or_border_that_ends_where_it_began_is_not_a_change() {
    let f = floating();
    f.area.set_open("a", false);
    f.area.reset();
    f.area.dock("a", DockSide::Left, 0);
    let before = f.area.state();
    let edge = f.area.shared.edges[DockSide::Left.index()];
    for (node, from) in [(edge, (202, 300)), (f.gap("a"), (100, 299))] {
        f.press(node, from);
        f.move_to(node, (from.0 + 30, from.1 + 30));
        f.move_to(node, from);
        f.release(node, from);
        assert_eq!(f.area.state(), before);
    }
    f.area
        .float("a", [dip(100.0), dip(100.0), dip(200.0), dip(240.0)]);
    f.drag(f.frame("a"), (298, 220), (298, 220));
    assert_eq!(f.messages(), 0);
}

#[test]
fn a_panel_that_joins_a_resized_side_gets_its_part() {
    let f = fixture(vec![
        panel("a"),
        panel("b"),
        panel("c").side(DockSide::Right),
    ]);
    f.drag(f.gap("a"), (100, 299), (100, 349));
    f.area.dock("c", DockSide::Left, 2);
    let height = |key| f.bounds(f.frame(key)).height();
    assert!((190..=205).contains(&height("c")), "{}", height("c"));
    assert!(height("a") > height("b"));

    f.area.reset();
    f.drag(f.gap("a"), (100, 299), (100, 349));
    f.area.dock("a", DockSide::Right, 0);
    assert!(height("c") > 250, "{}", height("c"));
}

#[test]
fn an_arrow_moves_a_panel_from_where_it_shows() {
    let f = two_panels();
    f.area
        .float("a", [dip(5000.0), dip(0.0), dip(200.0), dip(240.0)]);
    let caption = f.caption("a");
    f.key(caption, crate::message::Key::RIGHT);
    assert_eq!(f.messages(), 0, "it is at the edge");
    f.key(caption, crate::message::Key::LEFT);
    assert_eq!(f.bounds(f.frame("a")).left, 592);
    assert_eq!(f.messages(), 1);
}

#[test]
fn an_arrow_against_the_edge_is_not_a_change() {
    let f = two_panels();
    f.area
        .float("a", [dip(0.0), dip(0.0), dip(200.0), dip(240.0)]);
    f.key(f.caption("a"), crate::message::Key::LEFT);
    assert_eq!(f.messages(), 0);
}

#[test]
fn a_stored_length_of_any_size_is_cut_to_the_room_there_is() {
    let f = two_panels();
    let mut state = f.area.state();
    state.extents[0] = Some(dip(1.0e30));
    state.panels[0].float = [dip(1.0e30); 4];
    state.panels[1].length = DockLength::Fixed(dip(1.0e30));
    f.area.restore(&state);
    assert_eq!(f.bounds(f.frame("a")).width(), 715);
    f.area.dock("a", DockSide::Right, 0);
    assert!(f.bounds(f.frame("a")).width() <= 715);
}

#[test]
fn shares_of_any_size_fit_in_a_side() {
    let f = two_panels();
    let mut state = f.area.state();
    for weight in [1.0e38, f32::MAX, 0.0, f32::MIN_POSITIVE] {
        state.panels[0].length = DockLength::Fill(weight);
        state.panels[1].length = DockLength::Fill(weight);
        f.area.restore(&state);
        assert_eq!(f.bounds(f.frame("b")).bottom, 600);
        assert_eq!(f.bounds(f.frame("a")).height(), 297);
    }
}

#[test]
fn a_divider_moves_between_shares_of_any_size() {
    for weight in [0.0, f32::MIN_POSITIVE, f32::MAX] {
        let f = two_panels();
        let mut state = f.area.state();
        for panel in &mut state.panels {
            panel.length = DockLength::Fill(weight);
        }
        f.area.restore(&state);
        f.drag(f.gap("a"), (100, 299), (100, 349));
        assert_eq!(f.bounds(f.frame("a")).height(), 347, "{weight}");
        let state = f.area.state();
        f.area.reset();
        f.area.restore(&state);
        assert_eq!(f.bounds(f.frame("a")).height(), 347, "{weight}");
    }
}
