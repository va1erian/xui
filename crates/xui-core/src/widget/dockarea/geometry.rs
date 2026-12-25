#![forbid(unsafe_code)]

//! Where a [`DockState`] puts everything: pure pixel arithmetic, in the
//! area's own coordinates.

use super::state::{DockLength, DockSide, DockState};
use crate::geometry::{Point, Rect, Size};
use crate::layout::Dock;
use crate::units::{Dip, Px};

/// The height of a panel's caption.
pub(super) const CAPTION: Dip = Dip(24.0);
/// The thickness of the dividers that resize sides and panels.
const DIVIDER: Dip = Dip(5.0);
/// The border of a floating panel, which resizes it.
pub(super) const BORDER: Dip = Dip(4.0);
/// The least a side reaches into the area.
const MIN_EXTENT: Dip = Dip(48.0);
/// The least a docked panel takes along its side.
const MIN_LENGTH: Dip = Dip(48.0);
/// The least the content in the middle keeps on each axis, room permitting.
const MIN_CENTER: Dip = Dip(80.0);
/// The smallest floating panel.
pub(super) const MIN_FLOAT: (Dip, Dip) = (Dip(80.0), Dip(64.0));
/// How far a panel in a window of its own may be from the area's corner, in
/// pixels: the 16 bits of a window system's coordinates.
const DESKTOP: i32 = i16::MAX as i32;
/// The largest width or height of such a panel, in pixels, which is what a
/// graphics device can commonly draw on.
const LARGEST: i32 = DESKTOP / 2;
/// How near an edge without panels a pointer has to be to dock there.
const EDGE: Dip = Dip(24.0);

/// Where everything is, for one state and size.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Placed {
    /// The content in the middle.
    pub(super) center: Rect,
    /// Each panel's frame, by its place in the state; `None` when closed.
    pub(super) frames: Vec<Option<Rect>>,
    /// The divider after each docked panel that has a neighbour after it.
    pub(super) gaps: Vec<Option<Rect>>,
    /// The panels' part of each side in use.
    pub(super) strips: [Option<Rect>; 4],
    /// The divider between each side in use and the middle.
    pub(super) edges: [Option<Rect>; 4],
}

/// What a state is placed in.
pub(super) struct Space<'a> {
    pub(super) size: Size,
    pub(super) dpi: u32,
    /// Whether floating panels are windows of their own, which leave the area.
    pub(super) detached: bool,
    /// The height the panel with a key wants for its content at a width.
    pub(super) natural: &'a dyn Fn(&str, i32) -> i32,
}

impl Space<'_> {
    pub(super) fn px(&self, value: Dip) -> i32 {
        value.to_px(self.dpi).value().max(0)
    }

    /// Where a floating panel can be: in the area, or anywhere on the desktop.
    pub(super) fn room(&self) -> Rect {
        if self.detached {
            Rect::new(-DESKTOP, -DESKTOP, DESKTOP, DESKTOP)
        } else {
            Rect::from_size(self.size)
        }
    }

    /// The frame of a panel floating at `float`: inside its [`room`](Self::room),
    /// moved and then shrunk as far as that takes.
    pub(super) fn float_rect(&self, float: [Dip; 4]) -> Rect {
        let room = self.room();
        let size = |value: Dip, min: Dip, room: i32| {
            self.px(value).max(self.px(min)).min(room.min(LARGEST))
        };
        let width = size(float[2], MIN_FLOAT.0, room.width());
        let height = size(float[3], MIN_FLOAT.1, room.height());
        let place =
            |value: Dip, from: i32, to: i32| value.to_px(self.dpi).value().min(to).max(from);
        let left = place(float[0], room.left, room.right - width);
        let top = place(float[1], room.top, room.bottom - height);
        Rect::new(left, top, left + width, top + height)
    }

    /// How far `side` of `state` wants to reach into the area, its divider
    /// included.
    pub(super) fn reach(&self, state: &DockState, side: DockSide) -> i32 {
        // A tall panel laid across the window would leave little else.
        self.reach_up_to(state, side, self.size.height / 3)
    }

    /// The reach of `side` in an area of any size, with `tallest` for a top or
    /// bottom side whose extent nobody chose.
    pub(super) fn reach_up_to(&self, state: &DockState, side: DockSide, tallest: i32) -> i32 {
        if state.docked(side).next().is_none() {
            return 0;
        }
        let extent = match state.extents[side.index()] {
            Some(extent) => self.px(extent),
            None if side.stacks_down() => self.px(state.largest(side)),
            None => self.px(state.largest(side)).min(tallest),
        };
        // A stored extent can be any number.
        extent
            .max(self.px(MIN_EXTENT))
            .saturating_add(self.px(DIVIDER))
    }

    /// Docks panel `at` of `state` at `side` as [`DockState::dock`] does. A
    /// side in use keeps its extent, whatever the newcomer's size, and so does
    /// the one the panel was at last.
    pub(super) fn dock(&self, state: &mut DockState, at: usize, side: DockSide, index: usize) {
        state.panels[at].floating = true;
        let reach = self.reach(state, side);
        if reach > 0 {
            // An area not laid out yet has no extent to keep.
            if !self.size.is_empty() {
                state.extents[side.index()] = Some(Px(reach - self.px(DIVIDER)).to_dip(self.dpi));
            }
        } else if state.panels[at].side != side {
            state.extents[side.index()] = None;
        }
        state.dock(at, side, index);
    }

    /// Places `state`.
    pub(super) fn place(&self, state: &DockState) -> Placed {
        let members = DockSide::ALL.map(|side| state.docked(side).collect::<Vec<_>>());
        let mut reach = DockSide::ALL.map(|side| self.reach(state, side));
        let [left, right, top, bottom] = &mut reach;
        share(left, right, self.size.width - self.px(MIN_CENTER));
        share(top, bottom, self.size.height - self.px(MIN_CENTER));
        let [left, right, top, bottom] = reach.map(Px);
        let areas = Dock::new()
            .left_px(left)
            .right_px(right)
            .top_px(top)
            .bottom_px(bottom)
            .split(Rect::from_size(self.size), self.dpi);

        let count = state.panels.len();
        let mut placed = Placed {
            center: areas.fill,
            frames: vec![None; count],
            gaps: vec![None; count],
            ..Placed::default()
        };
        let sides = [areas.left, areas.right, areas.top, areas.bottom];
        for side in DockSide::ALL {
            let at = side.index();
            let Some(area) = sides[at].filter(|_| !members[at].is_empty()) else {
                continue;
            };
            let (strip, edge) = inner_edge(area, side, self.px(DIVIDER));
            placed.strips[at] = Some(strip);
            placed.edges[at] = Some(edge);
            self.fill_strip(state, &members[at], strip, side, &mut placed);
        }
        for (at, panel) in state.panels.iter().enumerate() {
            if panel.open && panel.floating {
                placed.frames[at] = Some(self.float_rect(panel.float));
            }
        }
        placed
    }

    /// Places the panels `members` one after the other in `strip`.
    fn fill_strip(
        &self,
        state: &DockState,
        members: &[usize],
        strip: Rect,
        side: DockSide,
        placed: &mut Placed,
    ) {
        let down = side.stacks_down();
        let along = if down { strip.height() } else { strip.width() };
        let between = members.len().saturating_sub(1) as i32;
        let divider = self.px(DIVIDER).min(along.max(0) / (2 * between.max(1)));
        let slots: Vec<Slot> = members
            .iter()
            .map(|&at| match state.panels[at].length {
                DockLength::Fill(weight) => Slot::Fill(weight),
                DockLength::Fixed(length) => Slot::Rigid(self.px(length)),
                DockLength::Fit if down => Slot::Rigid(
                    self.px(CAPTION)
                        .saturating_add((self.natural)(&state.panels[at].key, strip.width())),
                ),
                DockLength::Fit => Slot::Rigid(self.px(state.panels[at].float[2])),
            })
            .collect();
        let sizes = lengths(along - between * divider, &slots, self.px(MIN_LENGTH));
        let piece = |from: i32, to: i32| {
            if down {
                Rect::new(strip.left, strip.top + from, strip.right, strip.top + to)
            } else {
                Rect::new(strip.left + from, strip.top, strip.left + to, strip.bottom)
            }
        };
        let mut from = 0;
        for (index, (&at, size)) in members.iter().zip(sizes).enumerate() {
            placed.frames[at] = Some(piece(from, from + size));
            from += size;
            if index + 1 < members.len() {
                placed.gaps[at] = Some(piece(from, from + divider));
                from += divider;
            }
        }
    }

    /// Where a panel let go of at `point` docks: between the panels of the
    /// side under it, or at the edge without panels it is near. `None` leaves
    /// it floating.
    pub(super) fn drop_at(
        &self,
        state: &DockState,
        placed: &Placed,
        point: Point,
    ) -> Option<(DockSide, usize)> {
        // A panel that is a window of its own is let go outside to stay there.
        if self.detached && !Rect::from_size(self.size).contains(point) {
            return None;
        }
        // A pointer dragged out of the window still means the edge it left by.
        let point = Point::new(
            point.x.clamp(0, (self.size.width - 1).max(0)),
            point.y.clamp(0, (self.size.height - 1).max(0)),
        );
        for side in DockSide::ALL {
            if placed.strips[side.index()].is_some_and(|strip| strip.contains(point)) {
                let before = |frame: Rect| {
                    if side.stacks_down() {
                        point.y >= frame.top + frame.height() / 2
                    } else {
                        point.x >= frame.left + frame.width() / 2
                    }
                };
                let index = state
                    .docked(side)
                    .filter_map(|at| placed.frames[at])
                    .filter(|frame| before(*frame))
                    .count();
                return Some((side, index));
            }
        }
        DockSide::ALL
            .into_iter()
            .filter(|side| placed.strips[side.index()].is_none())
            .map(|side| {
                let distance = match side {
                    DockSide::Left => point.x,
                    DockSide::Right => self.size.width - 1 - point.x,
                    DockSide::Top => point.y,
                    DockSide::Bottom => self.size.height - 1 - point.y,
                };
                (distance, side)
            })
            .filter(|(distance, _)| *distance < self.px(EDGE))
            .min_by_key(|(distance, _)| *distance)
            .map(|(_, side)| (side, 0))
    }

    /// The least a docked panel takes along its side, its caption included.
    pub(super) fn min_length(&self) -> i32 {
        self.px(MIN_LENGTH)
    }
}

/// Shrinks `a` and `b` alike when together they are more than `room`.
fn share(a: &mut i32, b: &mut i32, room: i32) {
    let room = i64::from(room.max(0));
    let sum = i64::from(*a) + i64::from(*b);
    if sum > room {
        *a = (i64::from(*a) * room / sum) as i32;
        *b = room as i32 - *a;
    }
}

/// Splits a side's `area` into its panels' strip and the divider on the edge
/// that faces the middle.
fn inner_edge(area: Rect, side: DockSide, divider: i32) -> (Rect, Rect) {
    let Rect {
        left,
        top,
        right,
        bottom,
    } = area;
    let across = divider.min(area.width());
    let down = divider.min(area.height());
    match side {
        DockSide::Left => (
            Rect::new(left, top, right - across, bottom),
            Rect::new(right - across, top, right, bottom),
        ),
        DockSide::Right => (
            Rect::new(left + across, top, right, bottom),
            Rect::new(left, top, left + across, bottom),
        ),
        DockSide::Top => (
            Rect::new(left, top, right, bottom - down),
            Rect::new(left, bottom - down, right, bottom),
        ),
        DockSide::Bottom => (
            Rect::new(left, top + down, right, bottom),
            Rect::new(left, top, right, top + down),
        ),
    }
}

/// What a panel asks for along its side.
#[derive(Clone, Copy, Debug)]
pub(super) enum Slot {
    /// So many pixels.
    Rigid(i32),
    /// A share of the rest.
    Fill(f32),
}

/// Divides `total` pixels among `slots`, exactly. Each gets `min` if there is
/// room for that. Where the rigid ones ask for too much, the last give way
/// first; where nothing fills the rest, the last slot takes it.
pub(super) fn lengths(total: i32, slots: &[Slot], min: i32) -> Vec<i32> {
    let total = total.max(0);
    let Some(last) = slots.len().checked_sub(1) else {
        return Vec::new();
    };
    if i64::from(min) * slots.len() as i64 >= i64::from(total) {
        let each = total / slots.len() as i32;
        let mut sizes = vec![each; slots.len()];
        sizes[last] = total - each * last as i32;
        return sizes;
    }
    let mut sizes: Vec<i32> = slots
        .iter()
        .map(|slot| match slot {
            Slot::Rigid(size) => (*size).clamp(min, total),
            Slot::Fill(_) => min,
        })
        .collect();
    let mut over = sizes.iter().map(|size| i64::from(*size)).sum::<i64>() - i64::from(total);
    for size in sizes.iter_mut().rev() {
        let give = over.clamp(0, i64::from(*size - min));
        *size -= give as i32;
        over -= give;
    }
    // As `f64`, the sum of the weights is finite whatever they are.
    let mut fills: Vec<(usize, f64)> = slots
        .iter()
        .enumerate()
        .filter_map(|(at, slot)| match slot {
            Slot::Fill(weight) => Some((at, f64::from(weight.max(f32::EPSILON)))),
            Slot::Rigid(_) => None,
        })
        .collect();
    let mut room = total - sizes.iter().sum::<i32>() + min * fills.len() as i32;
    if fills.is_empty() {
        sizes[last] += room;
        return sizes;
    }
    // A share under the minimum is topped up to it, and the others divide what
    // that leaves.
    loop {
        let weights: f64 = fills.iter().map(|(_, weight)| weight).sum();
        let small = fills
            .iter()
            .position(|(_, weight)| f64::from(room) * weight / weights < f64::from(min));
        match small {
            Some(at) if fills.len() > 1 => {
                fills.remove(at);
                room -= min;
            }
            _ => break,
        }
    }
    for (done, (at, weight)) in fills.iter().enumerate() {
        let weights: f64 = fills[done..].iter().map(|(_, weight)| weight).sum();
        let after = (fills.len() - done - 1) as i32;
        // A share made from whole pixels (a dragged divider) gives them back,
        // whatever `f32` rounded off.
        let share = (f64::from(room) * weight / weights + 0.001) as i32;
        let size = if after == 0 {
            room
        } else {
            share.min(room - min * after).max(min)
        };
        sizes[*at] = size;
        room -= size;
    }
    sizes
}
