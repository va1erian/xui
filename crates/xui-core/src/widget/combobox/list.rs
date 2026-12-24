#![forbid(unsafe_code)]

//! Where the open list of a [`ComboBox`](super::ComboBox) goes and which of its
//! rows it shows.
//!
//! The list opens below its field when it fits there, else on the side of the
//! field with more room, cut to whole rows of the client area. A cut list
//! scrolls by whole rows.

use std::cell::Cell;

use crate::backend::Canvas;
use crate::geometry::Rect;
use crate::theme::Theme;
use crate::units::Dip;
use crate::widget::Orientation;
use crate::widget::scrollbar::{Scroll, ThumbState, thumb, thumb_color};

/// The width of the strip the scroll thumb runs in.
const THUMB_TRACK: Dip = Dip(8.0);
/// The rows one notch of the wheel scrolls.
const WHEEL_ROWS: usize = 3;

/// The rows the list shows, as it was last opened.
pub(super) struct List {
    /// The first row shown.
    first: Cell<usize>,
    /// How many rows are shown.
    rows: Cell<usize>,
    /// Whether the list hangs above its field.
    upward: Cell<bool>,
}

impl List {
    /// A list of `count` rows, all of them shown until it is opened.
    pub(super) fn new(count: usize) -> List {
        List {
            first: Cell::new(0),
            rows: Cell::new(count),
            upward: Cell::new(false),
        }
    }

    /// Places a list of `count` rows, each `row` high, against `field` in
    /// `client` (both in one coordinate space), scrolled to show `selected`,
    /// and returns its rectangle there. At least one row is shown, even where
    /// none fits.
    pub(super) fn open(
        &self,
        field: Rect,
        client: Rect,
        row: i32,
        count: usize,
        selected: usize,
    ) -> Rect {
        let below = client.bottom - field.bottom;
        let above = field.top - client.top;
        let upward = row * count as i32 > below && above > below;
        let space = if upward { above } else { below };
        let rows = ((space.max(0) / row) as usize).max(1).min(count);
        self.upward.set(upward);
        self.rows.set(rows);
        self.first.set(0);
        self.reveal(selected);
        let height = row * rows as i32;
        let top = if upward {
            field.top - height
        } else {
            field.bottom
        };
        Rect::new(field.left, top, field.right, top + height)
    }

    /// Whether the list hangs above its field.
    pub(super) fn upward(&self) -> bool {
        self.upward.get()
    }

    /// Scrolls as little as it takes to show row `index`.
    pub(super) fn reveal(&self, index: usize) {
        let rows = self.rows.get();
        if index < self.first.get() {
            self.first.set(index);
        } else if rows > 0 && index >= self.first.get() + rows {
            self.first.set(index + 1 - rows);
        }
    }

    /// Scrolls by a wheel turn of `delta` over a list of `count` rows, and
    /// returns whether the rows moved. Backends report a notch as 1 or as 120,
    /// so only the direction counts.
    pub(super) fn wheel(&self, delta: i16, count: usize) -> bool {
        let first = self.first.get();
        let max = count.saturating_sub(self.rows.get());
        let next = match delta.signum() {
            1 => first.saturating_sub(WHEEL_ROWS),
            -1 => (first + WHEEL_ROWS).min(max),
            _ => first,
        };
        self.first.set(next);
        next != first
    }

    /// The rows in view.
    pub(super) fn shown(&self) -> std::ops::Range<usize> {
        self.first.get()..self.first.get() + self.rows.get()
    }

    /// The top of the first row shown in a popup node spanning `bounds`. While
    /// an upward list unrolls, the node is shorter than its rows, which stay
    /// against its bottom edge.
    pub(super) fn top(&self, bounds: Rect, row: i32) -> i32 {
        if self.upward.get() {
            bounds.bottom - row * self.rows.get() as i32
        } else {
            bounds.top
        }
    }

    /// The row at the node-local `y` of a popup node `height` high.
    pub(super) fn row_at(&self, y: i32, height: i32, row: i32) -> Option<usize> {
        let y = y - self.top(Rect::new(0, 0, 0, height), row);
        let index = (y >= 0).then(|| (y / row) as usize)?;
        (index < self.rows.get()).then(|| self.first.get() + index)
    }

    /// Paints the scroll thumb, if rows are out of view, over the right edge of
    /// a popup node spanning `bounds`.
    pub(super) fn paint_thumb(
        &self,
        canvas: &mut dyn Canvas,
        theme: Theme,
        row: i32,
        count: usize,
    ) {
        let bounds = canvas.bounds();
        let top = self.top(bounds, row);
        let scroll = Scroll {
            viewport: row * self.rows.get() as i32,
            content: row * count as i32,
            offset: row * self.first.get() as i32,
        };
        let width = THUMB_TRACK.to_px(canvas.dpi()).value();
        let track = Rect::new(
            bounds.right - width,
            top,
            bounds.right,
            top + scroll.viewport,
        );
        if let Some(thumb) = thumb(track, scroll, Orientation::Vertical, canvas.dpi()) {
            let radius = thumb.width().min(thumb.height()) as f32 / 2.0;
            canvas.fill_rounded_rect(thumb, radius, thumb_color(theme, ThumbState::Normal));
        }
    }
}
