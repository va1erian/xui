#![forbid(unsafe_code)]

//! Panels that float in windows of their own.

use super::support::{Fixture, detachable_panels, refused_panels, two_panels};
use crate::backend::{Backend, Event};
use crate::geometry::Rect;
use crate::message::{Key, Modifiers};
use crate::units::{Dip, dip};
use crate::widget::DockSide;

fn place(x: f32, y: f32) -> [Dip; 4] {
    [dip(x), dip(y), dip(200.0), dip(240.0)]
}

/// "a" floating above and to the right of the area.
fn outside() -> Fixture {
    let f = detachable_panels();
    f.area.float("a", place(1150.0, -160.0));
    f
}

/// Whether "a" is in a window of its own, as the area and the backend tell it.
fn detached(f: &Fixture) -> bool {
    let shown = f.area.is_detached("a");
    assert_eq!(shown, f.backend.is_detached(f.frame("a")));
    shown
}

#[test]
fn a_floating_panel_is_detached_and_a_docked_one_is_not() {
    let f = outside();
    assert!(detached(&f));
    assert!(!f.area.is_detached("b"));
    assert!(!f.backend.is_detached(f.frame("b")));
}

#[test]
fn closing_a_detached_panel_hides_it_and_it_is_no_longer_detached() {
    let f = outside();
    f.area.set_open("a", false);
    assert!(!f.area.is_detached("a"));
    assert!(!f.visible(f.frame("a")));
}

#[test]
fn reopening_a_closed_floating_panel_shows_it_detached_again() {
    let f = outside();
    f.area.set_open("a", false);
    f.area.set_open("a", true);
    assert!(detached(&f));
    assert!(f.visible(f.frame("a")));
    assert_eq!(f.bounds(f.frame("a")), Rect::new(1150, -160, 1350, 80));
}

#[test]
fn dragging_a_caption_far_outside_floats_the_panel_there_in_its_own_window() {
    for (to, frame) in [
        ((1200, -150), Rect::new(1150, -160, 1350, 80)),
        ((-300, -150), Rect::new(-350, -160, -150, 80)),
    ] {
        let f = detachable_panels();
        let caption = f.caption("a");
        f.press(caption, (50, 10));
        f.move_to(caption, to);
        assert_eq!(f.messages(), 0, "not before the release");
        f.release(caption, to);
        assert_eq!(f.bounds(f.frame("a")), frame);
        assert!(f.panel_state("a").floating);
        assert!(detached(&f));
        assert_eq!(f.messages(), 1);
    }
}

#[test]
fn letting_go_just_outside_a_side_does_not_dock() {
    for to in [(805, 300), (-5, 300), (400, -5), (400, 605)] {
        let f = detachable_panels();
        f.drag(f.caption("a"), (50, 10), to);
        assert!(f.panel_state("a").floating, "{to:?}");
        assert!(detached(&f), "{to:?}");
    }
}

#[test]
fn dragging_a_detached_panel_back_near_a_side_docks_it() {
    let f = outside();
    f.drag(f.caption("a"), (1180, -150), (790, 300));
    let a = f.panel_state("a");
    assert_eq!((a.floating, a.side), (false, DockSide::Right));
    assert_eq!(f.bounds(f.frame("a")), Rect::new(600, 0, 800, 600));
    assert!(!detached(&f));
    assert!(f.visible(f.frame("a")));
}

#[test]
fn holding_ctrl_keeps_a_detached_panel_afloat_near_a_side() {
    let f = outside();
    let caption = f.caption("a");
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::NONE
    };
    f.press(caption, (1180, -150));
    f.move_with(caption, (790, 300), ctrl);
    f.release(caption, (790, 300));
    assert!(f.panel_state("a").floating);
    assert_eq!(f.bounds(f.frame("a")), Rect::new(760, 290, 960, 530));
    assert!(detached(&f));
}

#[test]
fn escape_during_a_drag_outside_restores_the_docked_panel() {
    let f = detachable_panels();
    let before = f.area.state();
    let caption = f.caption("a");
    f.press(caption, (50, 10));
    f.move_to(caption, (1200, -150));
    assert!(detached(&f));
    f.key(caption, Key::ESCAPE);
    assert_eq!(f.area.state(), before);
    assert_eq!(f.bounds(f.frame("a")), Rect::new(0, 0, 200, 297));
    assert!(!detached(&f));
    assert_eq!(f.messages(), 0);
}

#[test]
fn the_arrow_keys_move_a_detached_panel_past_the_areas_edges() {
    let f = detachable_panels();
    f.area.float("a", place(0.0, 0.0));
    f.key(f.caption("a"), Key::LEFT);
    f.key(f.caption("a"), Key::UP);
    assert_eq!(f.bounds(f.frame("a")), Rect::new(-8, -8, 192, 232));
    f.area.float("a", place(600.0, 360.0));
    f.key(f.caption("a"), Key::RIGHT);
    f.key(f.caption("a"), Key::DOWN);
    assert_eq!(f.bounds(f.frame("a")), Rect::new(608, 368, 808, 608));
}

#[test]
fn a_detached_panel_is_resized_past_the_areas_edges() {
    let f = detachable_panels();
    f.area.float("a", place(100.0, 100.0));
    f.drag(f.frame("a"), (298, 220), (998, 220));
    assert_eq!(f.bounds(f.frame("a")), Rect::new(100, 100, 1000, 340));
    f.drag(f.frame("a"), (101, 101), (-49, -49));
    assert_eq!(f.bounds(f.frame("a")), Rect::new(-50, -50, 1000, 340));
}

#[test]
fn a_moved_window_updates_the_floating_place_and_raises_nothing() {
    let f = outside();
    let (frame, to) = (f.frame("a"), Rect::new(900, -60, 1100, 180));
    f.backend.apply_moves(f.core.window(), &[(frame, to)]);
    f.send(frame, Event::Moved);
    assert_eq!(f.panel_state("a").float, place(900.0, -60.0));
    assert_eq!(f.messages(), 0);
    f.area.set_open("b", false);
    assert_eq!(f.bounds(frame), to, "a later relayout keeps it");
}

#[test]
fn a_closed_panel_stays_closed_to_keys_when_the_window_moves() {
    let f = outside();
    let (frame, caption) = (f.frame("a"), f.caption("a"));
    f.area.set_open("a", false);
    let to = Rect::new(900, -60, 1100, 180);
    f.backend.apply_moves(f.core.window(), &[(frame, to)]);
    f.send(frame, Event::Moved);
    f.key(caption, Key::RETURN);
    f.key(caption, Key::LEFT);
    let a = f.panel_state("a");
    assert_eq!((a.open, a.floating), (false, true));
    assert_eq!(a.float, place(900.0, -60.0), "where it opens again");
    assert_eq!(f.messages(), 0);
}

#[test]
fn a_restored_panel_is_no_larger_than_can_be_drawn() {
    let f = detachable_panels();
    let huge = dip(1.0e6);
    f.area.float("a", [dip(0.0), dip(0.0), huge, huge]);
    let size = f.bounds(f.frame("a")).size();
    assert_eq!((size.width, size.height), (16_383, 16_383));
}

#[test]
fn a_backend_without_windows_keeps_a_floating_panel_inside_the_area() {
    let f = refused_panels();
    f.area.float("a", place(1150.0, -160.0));
    assert_eq!(f.bounds(f.frame("a")), Rect::new(600, 0, 800, 240));
    assert!(!detached(&f));
    assert!(f.visible(f.frame("a")));
}

#[test]
fn a_backend_without_windows_drags_a_panel_to_the_same_place_as_an_ordinary_area() {
    let (plain, refused) = (two_panels(), refused_panels());
    for f in [&plain, &refused] {
        f.drag(f.caption("a"), (50, 10), (1200, -150));
    }
    assert_eq!(
        refused.bounds(refused.frame("a")),
        plain.bounds(plain.frame("a"))
    );
    assert!(!detached(&refused));
}

#[test]
fn a_backend_without_windows_stores_the_same_state_as_an_ordinary_area() {
    let (plain, refused) = (two_panels(), refused_panels());
    for f in [&plain, &refused] {
        f.drag(f.caption("a"), (50, 10), (1200, -150));
    }
    assert_eq!(refused.area.state(), plain.area.state());
}

#[test]
fn turning_detaching_off_brings_an_outside_panel_back_into_the_area() {
    let f = outside();
    f.area.set_detachable(false);
    assert_eq!(f.bounds(f.frame("a")), Rect::new(600, 0, 800, 240));
    assert!(!detached(&f));
    assert!(f.visible(f.frame("a")));
}
