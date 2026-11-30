#![forbid(unsafe_code)]

//! Press-and-drag bookkeeping the item views share: the drag distance and the
//! deferred collapse of a multi-selection.

use std::collections::BTreeSet;

use crate::geometry::Point;
use crate::message::Modifiers;
use crate::units::Dip;
use crate::widget::SelectionMode;

/// How far the pointer travels from a press before the gesture is a drag. The
/// Windows default (`SM_CXDRAG`/`SM_CYDRAG`) is 4 px at 96 DPI.
pub(crate) const DRAG_DISTANCE: Dip = Dip(4.0);

/// Whether `to` is past the drag distance from `from`, on either axis.
pub(crate) fn dragged(from: Point, to: Point, dpi: u32) -> bool {
    let limit = DRAG_DISTANCE.to_px(dpi).value().max(1);
    (to.x - from.x).abs() >= limit || (to.y - from.y).abs() >= limit
}

/// A plain press on an item that is already part of a multi-selection. Like
/// Explorer, the collapse to that one item waits for the button to come up
/// without a drag in between, so a press-and-drag carries the whole selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PendingCollapse {
    /// The pressed item, which the selection collapses to on release.
    pub(crate) item: usize,
    /// Where the press happened, in node-local pixels.
    pub(crate) at: Point,
}

impl PendingCollapse {
    /// The deferred collapse a press on `item` with `modifiers` starts, or
    /// `None` when the press should apply at once: a single-selection mode, a
    /// modifier, an unselected item or a selection of one.
    pub(crate) fn for_press(
        mode: SelectionMode,
        selected: &BTreeSet<usize>,
        item: usize,
        modifiers: Modifiers,
        at: Point,
    ) -> Option<PendingCollapse> {
        let plain = !modifiers.ctrl && !modifiers.shift;
        (mode != SelectionMode::Single && plain && selected.len() > 1 && selected.contains(&item))
            .then_some(PendingCollapse { item, at })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn selected(items: &[usize]) -> BTreeSet<usize> {
        items.iter().copied().collect()
    }

    #[test]
    fn the_drag_distance_scales_with_dpi() {
        let origin = Point::new(10, 10);
        assert!(!dragged(origin, Point::new(13, 7), 96));
        assert!(dragged(origin, Point::new(14, 10), 96));
        assert!(!dragged(origin, Point::new(15, 10), 192), "8 px at 200%");
    }

    #[test]
    fn only_a_plain_press_inside_a_multi_selection_defers() {
        let at = Point::new(0, 0);
        let many = selected(&[1, 2]);
        let multi = SelectionMode::Multi;
        assert!(PendingCollapse::for_press(multi, &many, 2, Modifiers::NONE, at).is_some());
        assert!(PendingCollapse::for_press(multi, &many, 3, Modifiers::NONE, at).is_none());
        assert!(
            PendingCollapse::for_press(multi, &selected(&[2]), 2, Modifiers::NONE, at).is_none()
        );
        let ctrl = Modifiers {
            ctrl: true,
            ..Modifiers::NONE
        };
        assert!(PendingCollapse::for_press(multi, &many, 2, ctrl, at).is_none());
        let single = SelectionMode::Single;
        assert!(PendingCollapse::for_press(single, &many, 2, Modifiers::NONE, at).is_none());
    }
}
