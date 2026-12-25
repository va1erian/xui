#![forbid(unsafe_code)]

use proptest::prelude::*;

use crate::geometry::{Point, Rect, Size};
use crate::units::{Dip, dip};
use crate::widget::dockarea::geometry::{Slot, Space, lengths};
use crate::widget::{DockLength, DockPanelState, DockSide, DockState};

fn slot() -> impl Strategy<Value = Slot> {
    prop_oneof![
        (0..3000i32).prop_map(Slot::Rigid),
        (0.0f32..1000.0).prop_map(Slot::Fill),
        (0.0..=f32::MAX).prop_map(Slot::Fill),
    ]
}

fn side() -> impl Strategy<Value = DockSide> {
    prop::sample::select(DockSide::ALL.to_vec())
}

fn length() -> impl Strategy<Value = DockLength> {
    prop_oneof![
        Just(DockLength::Fit),
        (0.0f32..900.0).prop_map(|v| DockLength::Fixed(dip(v))),
        (0.0f32..900.0).prop_map(DockLength::Fill),
        (0.0..=f32::MAX).prop_map(DockLength::Fill),
    ]
}

fn states(least: usize) -> impl Strategy<Value = DockState> {
    let panel = (
        any::<bool>(),
        any::<bool>(),
        side(),
        length(),
        [0.0f32..1500.0, 0.0f32..1500.0, 0.0f32..900.0, 0.0f32..900.0],
    );
    let extent = prop::option::of((0.0f32..1500.0).prop_map(dip));
    (
        prop::collection::vec(panel, least..7),
        [extent.clone(), extent.clone(), extent.clone(), extent],
    )
        .prop_map(|(panels, extents)| DockState {
            panels: panels
                .into_iter()
                .enumerate()
                .map(
                    |(at, (open, floating, side, length, float))| DockPanelState {
                        key: at.to_string(),
                        open,
                        floating,
                        side,
                        length,
                        float: float.map(Dip),
                    },
                )
                .collect(),
            extents,
        })
}

fn size() -> impl Strategy<Value = Size> {
    let axis = || prop_oneof![0..3i32, 0..200i32, 0..2000i32];
    (axis(), axis()).prop_map(|(w, h)| Size::new(w, h))
}

fn dpi() -> impl Strategy<Value = u32> {
    prop::sample::select(vec![96u32, 120, 144, 192, 288])
}

fn natural(_: &str, width: i32) -> i32 {
    width / 2
}

fn space(size: Size, dpi: u32) -> Space<'static> {
    Space {
        size,
        dpi,
        detached: false,
        natural: &natural,
    }
}

fn inside(rect: Rect, size: Size) -> bool {
    rect.left >= 0
        && rect.top >= 0
        && rect.right <= size.width
        && rect.bottom <= size.height
        && rect.width() >= 0
        && rect.height() >= 0
}

fn overlap(a: Rect, b: Rect) -> bool {
    !a.is_empty()
        && !b.is_empty()
        && a.left < b.right
        && b.left < a.right
        && a.top < b.bottom
        && b.top < a.bottom
}

proptest! {
    #[test]
    fn lengths_fill_the_total_exactly(
        total in -10..5000i32,
        slots in prop::collection::vec(slot(), 0..7),
        min in 0..200i32,
    ) {
        let sizes = lengths(total, &slots, min);
        prop_assert_eq!(sizes.len(), slots.len());
        if !slots.is_empty() {
            prop_assert_eq!(sizes.iter().sum::<i32>(), total.max(0));
        }
        prop_assert!(sizes.iter().all(|size| *size >= 0), "{:?}", sizes);
        if i64::from(min) * slots.len() as i64 <= i64::from(total) {
            prop_assert!(sizes.iter().all(|size| *size >= min), "{:?}", sizes);
        }
    }

    #[test]
    fn rigid_slots_are_exact_when_a_fill_can_take_the_rest(
        rigid in prop::collection::vec(0..500i32, 0..5),
        weight in 0.0f32..10.0,
        min in 0..100i32,
        spare in 0..500i32,
    ) {
        let wanted: Vec<i32> = rigid.iter().map(|size| (*size).max(min)).collect();
        let total = wanted.iter().sum::<i32>() + min + spare;
        let mut slots: Vec<Slot> = rigid.into_iter().map(Slot::Rigid).collect();
        slots.insert(0, Slot::Fill(weight));
        let sizes = lengths(total, &slots, min);
        prop_assert_eq!(&sizes[1..], &wanted[..]);
    }

    #[test]
    fn everything_placed_lies_in_the_area_without_docked_overlaps(
        state in states(0),
        size in size(),
        dpi in dpi(),
    ) {
        let placed = space(size, dpi).place(&state);
        let mut docked = vec![placed.center];
        docked.extend(placed.edges.iter().flatten().copied());
        docked.extend(placed.gaps.iter().flatten().copied());
        for (panel, frame) in state.panels.iter().zip(&placed.frames) {
            prop_assert_eq!(frame.is_some(), panel.open);
            let Some(frame) = *frame else { continue };
            prop_assert!(inside(frame, size), "{:?} outside {:?}", frame, size);
            if !panel.floating {
                docked.push(frame);
            }
        }
        for (at, rect) in docked.iter().enumerate() {
            prop_assert!(inside(*rect, size), "{:?} outside {:?}", rect, size);
            for other in &docked[at + 1..] {
                prop_assert!(!overlap(*rect, *other), "{:?} over {:?}", rect, other);
            }
        }
    }

    #[test]
    fn a_drop_docks_the_panel_at_the_index_it_showed(
        mut state in states(1),
        size in size(),
        dpi in dpi(),
        pick in any::<prop::sample::Index>(),
        x in -100..2100i32,
        y in -100..2100i32,
    ) {
        let at = pick.index(state.panels.len());
        (state.panels[at].open, state.panels[at].floating) = (true, true);
        let space = space(size, dpi);
        let placed = space.place(&state);
        if let Some((side, index)) = space.drop_at(&state, &placed, Point::new(x, y)) {
            let key = state.panels[at].key.clone();
            state.dock(at, side, index);
            let landed = state.docked(side).position(|at| state.panels[at].key == key);
            prop_assert_eq!(landed, Some(index));
        }
    }
}

fn floating_only() -> DockState {
    DockState {
        panels: vec![DockPanelState {
            key: "a".to_owned(),
            open: true,
            floating: true,
            side: DockSide::Left,
            length: DockLength::Fill(1.0),
            float: [dip(0.0), dip(0.0), dip(200.0), dip(100.0)],
        }],
        extents: [None; 4],
    }
}

#[test]
fn a_drop_near_an_empty_edge_docks_there_and_the_middle_does_not() {
    let space = space(Size::new(800, 600), 96);
    let state = floating_only();
    let placed = space.place(&state);
    let at = |x, y| space.drop_at(&state, &placed, Point::new(x, y));
    assert_eq!(at(23, 300), Some((DockSide::Left, 0)));
    assert_eq!(at(776, 300), Some((DockSide::Right, 0)));
    assert_eq!(at(400, 23), Some((DockSide::Top, 0)));
    assert_eq!(at(400, 576), Some((DockSide::Bottom, 0)));
    assert_eq!(at(24, 300), None);
    assert_eq!(at(400, 300), None);
    assert_eq!(at(-50, 300), Some((DockSide::Left, 0)));
    assert_eq!(at(400, 5000), Some((DockSide::Bottom, 0)));
}

#[test]
fn a_drop_on_a_strip_docks_before_or_after_by_the_half_it_is_on() {
    let space = space(Size::new(800, 600), 96);
    for side in DockSide::ALL {
        let mut state = floating_only();
        (state.panels[0].floating, state.panels[0].side) = (false, side);
        let placed = space.place(&state);
        let frame = placed.frames[0].unwrap();
        let (mid_x, mid_y) = (
            frame.left + frame.width() / 2,
            frame.top + frame.height() / 2,
        );
        let (before, after) = if side.stacks_down() {
            ((mid_x, mid_y - 1), (mid_x, mid_y))
        } else {
            ((mid_x - 1, mid_y), (mid_x, mid_y))
        };
        for ((x, y), index) in [(before, 0), (after, 1)] {
            let got = space.drop_at(&state, &placed, Point::new(x, y));
            assert_eq!(got, Some((side, index)), "{side:?}");
        }
    }
}

#[test]
fn a_floating_panel_is_moved_and_then_shrunk_into_the_area() {
    let space = space(Size::new(300, 200), 96);
    let float = |x, y, w, h| space.float_rect([dip(x), dip(y), dip(w), dip(h)]);
    assert_eq!(
        float(250.0, 190.0, 100.0, 80.0),
        Rect::new(200, 120, 300, 200)
    );
    assert_eq!(float(10.0, 10.0, 900.0, 900.0), Rect::new(0, 0, 300, 200));
    assert_eq!(float(0.0, 0.0, 1.0, 1.0), Rect::new(0, 0, 80, 64));
}
