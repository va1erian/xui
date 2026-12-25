#![forbid(unsafe_code)]

//! [`DockState`]: which panels are open, where they are docked and where they
//! float. Plain data in design units, with the changes a drag makes to it.

use crate::units::Dip;

/// An edge of a [`DockArea`](super::DockArea) that panels dock at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DockSide {
    /// The left edge; its panels stack downwards.
    #[default]
    Left,
    /// The right edge; its panels stack downwards.
    Right,
    /// The top edge, across the whole width; its panels sit side by side.
    Top,
    /// The bottom edge, across the whole width; its panels sit side by side.
    Bottom,
}

impl DockSide {
    /// Every side, in the order of [`DockState::extents`].
    pub const ALL: [DockSide; 4] = [
        DockSide::Left,
        DockSide::Right,
        DockSide::Top,
        DockSide::Bottom,
    ];

    pub(super) const fn index(self) -> usize {
        self as usize
    }

    /// Whether the side's panels stack downwards (they sit side by side
    /// otherwise).
    pub(super) const fn stacks_down(self) -> bool {
        matches!(self, DockSide::Left | DockSide::Right)
    }
}

/// How much of its side a docked panel takes, along the direction the side's
/// panels follow one another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DockLength {
    /// What the panel's content needs at the side's width. Beside other panels
    /// (at the top or the bottom) it is the panel's floating width.
    Fit,
    /// This much, the caption included.
    Fixed(Dip),
    /// A share of what the other panels leave, by weight.
    Fill(f32),
}

/// Where one panel is, and where it returns to.
#[derive(Clone, Debug, PartialEq)]
pub struct DockPanelState {
    /// The key the panel was created with.
    pub key: String,
    /// Whether the panel is shown.
    pub open: bool,
    /// Whether the panel floats over the area instead of being docked.
    pub floating: bool,
    /// The side the panel is docked at, or was before it floated.
    pub side: DockSide,
    /// How much of its side the panel takes while docked.
    pub length: DockLength,
    /// The panel's place while floating, as `[x, y, width, height]` from the
    /// area's top-left corner. A panel in a window of its own can be outside
    /// the area, so `x` and `y` can be negative.
    pub float: [Dip; 4],
}

/// The arrangement of a [`DockArea`](super::DockArea)'s panels: plain data, so
/// an app can store it and [`restore`](super::DockArea::restore) it later.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DockState {
    /// Every panel. Panels docked at the same side follow one another in this
    /// order.
    pub panels: Vec<DockPanelState>,
    /// How far each side reaches into the area, in the order of
    /// [`DockSide::ALL`]; `None` takes the floating size of its largest panel,
    /// at the top and the bottom up to a third of the area's height.
    pub extents: [Option<Dip>; 4],
}

/// Whether `value` is a length a layout can use.
fn usable(value: Dip) -> bool {
    value.value().is_finite() && value.value() >= 0.0
}

impl DockState {
    /// The panels docked and shown at `side`, in order.
    pub(super) fn docked(&self, side: DockSide) -> impl Iterator<Item = usize> + '_ {
        self.panels
            .iter()
            .enumerate()
            .filter(move |(_, panel)| panel.open && !panel.floating && panel.side == side)
            .map(|(at, _)| at)
    }

    /// The place in [`panels`](Self::panels) of the panel `key`.
    pub(super) fn position(&self, key: &str) -> Option<usize> {
        self.panels.iter().position(|panel| panel.key == key)
    }

    /// The floating width (or height, at the top and bottom) of the largest
    /// panel docked at `side`.
    pub(super) fn largest(&self, side: DockSide) -> Dip {
        let across = if side.stacks_down() { 2 } else { 3 };
        let sizes = self.docked(side).map(|at| self.panels[at].float[across]);
        Dip(sizes.map(Dip::value).fold(0.0, f32::max))
    }

    /// Docks panel `at` at `side`, before the panel that is `index`-th there
    /// without it (after the last one when there are fewer).
    pub(super) fn dock(&mut self, at: usize, side: DockSide, index: usize) {
        self.panels[at].floating = true;
        let neighbours: Vec<usize> = self.docked(side).collect();
        let target = match neighbours.get(index) {
            Some(&next) => next,
            None => neighbours.last().map_or(at, |last| last + 1),
        };
        let mut panel = self.panels.remove(at);
        if panel.side.stacks_down() != side.stacks_down()
            && matches!(panel.length, DockLength::Fixed(_))
        {
            // A height says nothing about the width to take, or the reverse.
            panel.length = DockLength::Fill(1.0);
        }
        panel.open = true;
        panel.floating = false;
        panel.side = side;
        let target = if target > at { target - 1 } else { target };
        self.panels.insert(target, panel);
    }

    /// Takes over what `saved` says about the panels both know. A panel only
    /// `saved` knows is ignored, one it does not mention stays as it is, and a
    /// length that is not a usable number is left out.
    pub(super) fn adopt(&mut self, saved: &DockState) {
        let mut rest = std::mem::take(&mut self.panels);
        for panel in &saved.panels {
            let Some(at) = rest.iter().position(|known| known.key == panel.key) else {
                continue;
            };
            let known = rest.remove(at);
            let length = match panel.length {
                DockLength::Fixed(length) if !usable(length) => known.length,
                DockLength::Fill(weight) if !usable(Dip(weight)) => known.length,
                length => length,
            };
            let [x, y, width, height] = panel.float;
            let placed = x.value().is_finite() && y.value().is_finite();
            let float = if placed && usable(width) && usable(height) {
                panel.float
            } else {
                known.float
            };
            self.panels.push(DockPanelState {
                length,
                float,
                ..panel.clone()
            });
        }
        self.panels.append(&mut rest);
        self.extents = saved.extents.map(|extent| extent.filter(|e| usable(*e)));
    }
}
