#![forbid(unsafe_code)]

use super::support::two_panels;
use crate::backend::Event;
use crate::geometry::Rect;
use crate::message::{Key, Modifiers};
use crate::widget::DockSide;

#[test]
fn mounting_docks_the_panels_one_after_the_other() {
    let f = two_panels();
    assert_eq!(f.bounds(f.area.id()), Rect::new(0, 0, 800, 600));
    assert_eq!(f.bounds(f.frame("a")), Rect::new(0, 0, 200, 297));
    assert_eq!(f.bounds(f.gap("a")), Rect::new(0, 297, 200, 302));
    assert_eq!(f.bounds(f.frame("b")), Rect::new(0, 302, 200, 600));
    assert_eq!(f.bounds(f.caption("b")), Rect::new(0, 302, 200, 326));
    assert!(!f.visible(f.gap("b")), "nothing follows the last panel");
    assert_eq!(f.messages(), 0);
}

#[test]
fn clicking_the_close_button_closes_the_panel_and_raises_the_message_once() {
    let f = two_panels();
    let caption = f.caption("a");
    f.press(caption, (188, 12));
    f.release(caption, (188, 12));
    assert!(!f.area.is_open("a"));
    assert!(!f.visible(f.frame("a")));
    assert_eq!(f.bounds(f.frame("b")), Rect::new(0, 0, 200, 600));
    assert_eq!(f.messages(), 1);
    assert_eq!(f.backend.captured(), None);
}

#[test]
fn letting_go_of_the_close_button_elsewhere_closes_nothing() {
    let f = two_panels();
    let caption = f.caption("a");
    f.press(caption, (188, 12));
    f.release(caption, (100, 12));
    assert!(f.area.is_open("a"));
    assert_eq!(f.messages(), 0);
}

#[test]
fn a_drag_shorter_than_the_threshold_does_nothing() {
    let f = two_panels();
    let before = f.area.state();
    f.drag(f.caption("a"), (50, 10), (53, 13));
    assert_eq!(f.area.state(), before);
    assert_eq!(f.messages(), 0);
}

#[test]
fn dragging_a_caption_to_the_middle_floats_the_panel_under_the_pointer() {
    let f = two_panels();
    let caption = f.caption("a");
    f.press(caption, (50, 10));
    assert_eq!(f.backend.captured(), Some(caption));
    f.move_to(caption, (400, 300));
    f.move_to(caption, (410, 305));
    assert_eq!(f.bounds(f.frame("a")), Rect::new(360, 295, 560, 535));
    assert_eq!(f.messages(), 0, "not before the release");
    f.release(caption, (410, 305));
    assert!(f.panel_state("a").floating);
    assert_eq!(f.bounds(f.frame("b")), Rect::new(0, 0, 200, 600));
    assert_eq!(f.messages(), 1);
    assert_eq!(f.backend.captured(), None);
}

#[test]
fn dropping_near_an_empty_side_docks_where_the_preview_showed() {
    let f = two_panels();
    let caption = f.caption("a");
    let preview = f.area.shared.preview;
    f.press(caption, (50, 10));
    f.move_to(caption, (790, 300));
    assert!(f.visible(preview));
    let shown = f.bounds(preview);
    f.release(caption, (790, 300));
    assert!(!f.visible(preview));
    let a = f.panel_state("a");
    assert_eq!((a.floating, a.side), (false, DockSide::Right));
    assert_eq!(f.bounds(f.frame("a")), shown);
    assert_eq!(shown, Rect::new(600, 0, 800, 600));
    assert_eq!(f.messages(), 1);
}

#[test]
fn dropping_on_the_lower_half_of_a_panel_docks_after_it() {
    let f = two_panels();
    f.drag(f.caption("a"), (50, 10), (100, 500));
    assert_eq!(f.keys(), ["b", "a"]);
    assert!(!f.panel_state("a").floating);
    assert_eq!(f.bounds(f.frame("a")), Rect::new(0, 302, 200, 600));
}

#[test]
fn holding_ctrl_keeps_a_dragged_panel_afloat() {
    let f = two_panels();
    let caption = f.caption("a");
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::NONE
    };
    f.press(caption, (50, 10));
    f.move_with(caption, (790, 300), ctrl);
    assert!(!f.visible(f.area.shared.preview));
    f.release(caption, (790, 300));
    assert!(f.panel_state("a").floating);
}

#[test]
fn escape_during_a_drag_restores_the_arrangement_and_raises_nothing() {
    let f = two_panels();
    let before = f.area.state();
    let caption = f.caption("a");
    f.press(caption, (50, 10));
    f.move_to(caption, (790, 300));
    f.key(caption, Key::ESCAPE);
    assert_eq!(f.area.state(), before);
    assert_eq!(f.bounds(f.frame("a")), Rect::new(0, 0, 200, 297));
    assert!(!f.visible(f.area.shared.preview));
    assert_eq!(f.backend.captured(), None);
    f.release(caption, (790, 300));
    assert_eq!(f.area.state(), before);
    assert_eq!(f.messages(), 0);
}

#[test]
fn losing_the_capture_during_a_drag_restores_the_arrangement() {
    let f = two_panels();
    let before = f.area.state();
    let caption = f.caption("a");
    f.press(caption, (50, 10));
    f.move_to(caption, (400, 300));
    f.send(caption, Event::CaptureChanged);
    assert_eq!(f.area.state(), before);
    assert_eq!(f.messages(), 0);
}

#[test]
fn a_programmatic_change_ends_a_drag_in_progress() {
    let f = two_panels();
    let caption = f.caption("a");
    f.press(caption, (50, 10));
    f.move_to(caption, (400, 300));
    f.area.set_open("b", false);
    assert_eq!(f.backend.captured(), None);
    assert!(!f.panel_state("a").floating);
    assert!(!f.area.is_open("b"));
    assert_eq!(f.messages(), 0);
}

#[test]
fn a_double_click_on_the_caption_floats_and_docks_the_panel() {
    let f = two_panels();
    f.double_click(f.caption("a"), (50, 10));
    assert!(f.panel_state("a").floating);
    assert_eq!(f.bounds(f.frame("a")), Rect::new(48, 48, 248, 288));
    f.double_click(f.caption("a"), (100, 60));
    assert!(!f.panel_state("a").floating);
    assert_eq!(f.bounds(f.frame("a")), Rect::new(0, 0, 200, 297));
    assert_eq!(f.messages(), 2);
}

#[test]
fn a_double_click_on_the_close_button_does_not_float_the_panel() {
    let f = two_panels();
    f.double_click(f.caption("a"), (188, 12));
    assert!(!f.panel_state("a").floating);
    assert_eq!(f.messages(), 0);
}

#[test]
fn pressing_inside_a_floating_panel_brings_it_to_the_front() {
    let f = two_panels();
    f.area.float("a", [48.0.into(); 4]);
    f.area.float("b", [60.0.into(); 4]);
    assert_eq!(*f.area.shared.stacking.borrow(), [0, 1]);
    let content = f.area.shared.panels.borrow()[0].content.id();
    f.press(content, (60, 90));
    assert_eq!(*f.area.shared.stacking.borrow(), [1, 0]);
}
