#![forbid(unsafe_code)]

use std::rc::Rc;

use super::support::{fixture, panel, two_panels};
use crate::arrange::{LayoutExt, column, dock_area};
use crate::geometry::Rect;
use crate::layout::Constraints;
use crate::units::dip;
use crate::widget::{DockSide, DockState, Placeable};

#[test]
fn two_panels_with_one_key_fail_to_mount() {
    let f = fixture(Vec::new());
    let dock = dock_area(column()).panel(panel("a")).panel(panel("a"));
    assert!(f.ui.mount(column().child(dock.fill(1))).is_err());
}

#[test]
fn programmatic_changes_raise_no_message() {
    let f = two_panels();
    f.area.set_open("a", false);
    f.area.set_open("a", true);
    f.area.dock("a", DockSide::Top, 0);
    f.area
        .float("b", [dip(10.0), dip(20.0), dip(100.0), dip(90.0)]);
    assert_eq!(f.bounds(f.frame("b")), Rect::new(10, 20, 110, 110));
    let saved = f.area.state();
    f.area.reset();
    f.area.restore(&saved);
    assert_eq!(f.messages(), 0);
}

#[test]
fn a_closed_panel_opens_again_where_it_was() {
    let f = two_panels();
    f.area.set_open("b", false);
    assert!(!f.area.is_open("b"));
    assert!(!f.visible(f.frame("b")));
    assert!(!f.visible(f.gap("a")));
    assert_eq!(f.bounds(f.frame("a")), Rect::new(0, 0, 200, 600));
    f.area.set_open("b", true);
    assert_eq!(f.bounds(f.frame("b")), Rect::new(0, 302, 200, 600));
}

#[test]
fn closing_every_panel_of_a_side_gives_the_middle_its_room() {
    let f = two_panels();
    f.area.set_open("a", false);
    f.area.set_open("b", false);
    let shared = &f.area.shared;
    assert_eq!(f.bounds(shared.center.id()), Rect::new(0, 0, 800, 600));
    assert!(!f.visible(shared.edges[0]));
}

#[test]
fn unknown_keys_do_nothing() {
    let f = two_panels();
    let before = f.area.state();
    f.area.set_open("zz", true);
    f.area.dock("zz", DockSide::Right, 0);
    f.area.float("zz", [dip(1.0); 4]);
    assert!(!f.area.is_open("zz"));
    assert_eq!(f.area.state(), before);
}

#[test]
fn reset_goes_back_to_the_arrangement_at_creation() {
    let f = two_panels();
    let initial = f.area.state();
    f.area.dock("a", DockSide::Right, 0);
    f.area.set_open("b", false);
    f.area.reset();
    assert_eq!(f.area.state(), initial);
    assert_eq!(f.bounds(f.frame("a")), Rect::new(0, 0, 200, 297));
}

#[test]
fn restore_brings_back_a_stored_arrangement() {
    let f = two_panels();
    f.area.dock("a", DockSide::Bottom, 0);
    let saved = f.area.state();
    let placed = f.bounds(f.frame("a"));
    f.area.reset();
    f.area.restore(&saved);
    assert_eq!(f.area.state(), saved);
    assert_eq!(f.bounds(f.frame("a")), placed);
    f.area.restore(&DockState::default());
    assert_eq!(f.area.state().panels, saved.panels);
}

#[test]
fn dropping_the_area_destroys_its_nodes_and_leaves_no_handler() {
    let f = two_panels();
    let shared = Rc::downgrade(&f.area.shared);
    let mut nodes = vec![
        f.area.id(),
        f.area.shared.center.id(),
        f.area.shared.preview,
    ];
    nodes.extend(f.area.shared.edges);
    for panel in f.area.shared.panels.borrow().iter() {
        nodes.extend([panel.frame, panel.caption, panel.gap, panel.content.id()]);
    }
    assert!(nodes.iter().all(|id| f.backend.has_node(*id)));

    drop((f.mounted, f.area));

    assert!(nodes.iter().all(|id| !f.backend.has_node(*id)));
    assert!(shared.upgrade().is_none(), "no painter or mapper is left");
    assert!(f.core.router().is_empty());
}

#[test]
fn the_size_it_asks_for_does_not_depend_on_the_size_it_has() {
    let f = fixture(vec![panel("a").side(DockSide::Bottom)]);
    let constraints = Constraints::unbounded(96);
    let wanted = f.area.measure(&f.ui, constraints);
    f.backend.resize_window(f.core.window(), 500, 300);
    f.ui.relayout();
    assert_eq!(f.area.measure(&f.ui, constraints), wanted);
}

#[test]
fn docking_before_the_area_has_a_size_fixes_no_extent() {
    let f = fixture(vec![
        panel("a").side(DockSide::Bottom),
        panel("b").side(DockSide::Bottom),
    ]);
    f.ui.apply_moves(&[(f.area.id(), Rect::default())]);
    f.area.dock("b", DockSide::Bottom, 0);
    assert_eq!(f.area.state().extents, [None; 4]);
}
