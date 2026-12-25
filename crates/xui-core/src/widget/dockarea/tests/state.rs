#![forbid(unsafe_code)]

use crate::units::{Dip, dip};
use crate::widget::{DockLength, DockPanelState, DockSide, DockState};

use DockSide::{Bottom, Left, Right, Top};

fn panel(key: &str, side: DockSide) -> DockPanelState {
    DockPanelState {
        key: key.to_owned(),
        open: true,
        floating: false,
        side,
        length: DockLength::Fill(1.0),
        float: [dip(10.0), dip(10.0), dip(200.0), dip(100.0)],
    }
}

fn state(panels: &[(&str, DockSide)]) -> DockState {
    DockState {
        panels: panels.iter().map(|&(key, side)| panel(key, side)).collect(),
        extents: [None; 4],
    }
}

fn keys(state: &DockState) -> Vec<&str> {
    state.panels.iter().map(|p| p.key.as_str()).collect()
}

fn three() -> DockState {
    state(&[("a", Left), ("b", Left), ("c", Left)])
}

#[test]
fn docking_forward_in_the_same_side_counts_without_the_panel() {
    let mut s = three();
    s.dock(0, Left, 1);
    assert_eq!(keys(&s), ["b", "a", "c"]);
}

#[test]
fn docking_backward_in_the_same_side_goes_before_the_panel_there() {
    let mut s = three();
    s.dock(2, Left, 0);
    assert_eq!(keys(&s), ["c", "a", "b"]);
}

#[test]
fn an_index_past_the_end_docks_last() {
    let mut s = three();
    s.dock(0, Left, 99);
    assert_eq!(keys(&s), ["b", "c", "a"]);
}

#[test]
fn docking_onto_another_side_goes_between_its_panels() {
    let mut s = state(&[("a", Left), ("x", Right), ("y", Right)]);
    s.dock(0, Right, 1);
    assert_eq!(keys(&s), ["x", "a", "y"]);
    assert_eq!(s.panels[1].side, Right);
}

#[test]
fn docking_opens_and_docks_a_closed_floating_panel() {
    let mut s = state(&[("a", Left)]);
    (s.panels[0].open, s.panels[0].floating) = (false, true);
    s.dock(0, Top, 0);
    let a = &s.panels[0];
    assert_eq!((a.open, a.floating, a.side), (true, false, Top));
}

#[test]
fn a_fixed_length_becomes_a_share_when_the_axis_changes() {
    let mut s = state(&[("a", Left)]);
    s.panels[0].length = DockLength::Fixed(dip(120.0));
    s.dock(0, Right, 0);
    assert_eq!(s.panels[0].length, DockLength::Fixed(dip(120.0)));
    s.dock(0, Bottom, 0);
    assert_eq!(s.panels[0].length, DockLength::Fill(1.0));
    s.panels[0].length = DockLength::Fit;
    s.dock(0, Left, 0);
    assert_eq!(s.panels[0].length, DockLength::Fit);
}

#[test]
fn adopting_ignores_unknown_keys_and_keeps_unmentioned_panels() {
    let mut s = three();
    let mut saved = state(&[("zz", Top), ("c", Right), ("a", Bottom), ("c", Top)]);
    saved.extents[0] = Some(dip(90.0));
    s.adopt(&saved);
    assert_eq!(keys(&s), ["c", "a", "b"]);
    assert_eq!(
        s.panels.iter().map(|p| p.side).collect::<Vec<_>>(),
        [Right, Bottom, Left]
    );
    assert_eq!(s.extents, saved.extents);
}

#[test]
fn adopting_leaves_out_lengths_no_layout_can_use() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0] {
        for length in [DockLength::Fixed(Dip(bad)), DockLength::Fill(bad)] {
            let mut s = state(&[("a", Left)]);
            let mut saved = state(&[("a", Right)]);
            saved.panels[0].length = length;
            saved.panels[0].float[3] = Dip(bad);
            saved.extents = [Some(Dip(bad)); 4];
            s.adopt(&saved);
            let a = &s.panels[0];
            assert_eq!(a.side, Right, "the rest is taken over");
            assert_eq!(a.length, DockLength::Fill(1.0), "{length:?}");
            assert_eq!(a.float, panel("a", Left).float, "{bad}");
            assert_eq!(s.extents, [None; 4], "{bad}");
        }
    }
}

#[test]
fn adopting_takes_a_floating_place_left_of_and_above_the_area() {
    let mut s = state(&[("a", Left)]);
    let mut saved = s.clone();
    saved.panels[0].float = [dip(-350.0), dip(-160.0), dip(200.0), dip(100.0)];
    s.adopt(&saved);
    assert_eq!(s.panels[0].float, saved.panels[0].float);
}

#[test]
fn adopting_keeps_the_known_place_over_a_nan_corner_or_a_negative_size() {
    for (field, bad) in [(0, f32::NAN), (1, f32::NAN), (2, -1.0), (3, -1.0)] {
        let mut s = state(&[("a", Left)]);
        let mut saved = s.clone();
        saved.panels[0].float = [dip(-5.0), dip(-5.0), dip(300.0), dip(150.0)];
        saved.panels[0].float[field] = Dip(bad);
        s.adopt(&saved);
        assert_eq!(s.panels[0].float, panel("a", Left).float, "{field}: {bad}");
    }
}

#[test]
fn adopting_its_own_state_changes_nothing() {
    let mut s = state(&[("a", Left), ("b", Top), ("c", Bottom)]);
    s.panels[0].length = DockLength::Fit;
    s.panels[1].length = DockLength::Fixed(dip(0.0));
    (s.panels[2].open, s.panels[2].floating) = (false, true);
    s.extents = [Some(dip(100.0)), None, Some(dip(0.0)), None];
    let saved = s.clone();
    s.adopt(&saved);
    assert_eq!(s, saved);
}
