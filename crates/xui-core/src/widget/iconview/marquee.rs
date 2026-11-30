#![forbid(unsafe_code)]

//! Rubber-band (marquee) selection: a left press on empty space in
//! [`SelectionMode::Multi`] followed by a drag selects every tile the rectangle
//! touches, live, and scrolls the view while the pointer is above or below it.
//!
//! [`SelectionMode::Multi`]: crate::widget::SelectionMode::Multi

use std::collections::BTreeSet;
use std::rc::Rc;

use super::events::{Ctx, emit_changed, selection_snapshot};
use super::layout;
use super::state::{State, Viewport};
use crate::backend::TimerId;
use crate::geometry::{Point, Rect};
use crate::widget::press;

/// How often the view scrolls while the pointer is held outside it.
const SCROLL_MILLIS: u32 = 50;

/// One rubber-band gesture, from the press to the release.
pub(crate) struct Marquee {
    /// The press point in content coordinates, so it stays put as the view
    /// scrolls.
    origin: Point,
    /// The last pointer position, node-local.
    pointer: Point,
    /// The selection Ctrl held at the press toggles against; empty otherwise.
    base: BTreeSet<usize>,
    /// Whether the pointer has travelled past the drag distance. Until then
    /// there is no rectangle and nothing is selected.
    active: bool,
    /// The auto-scroll timer and its listener token.
    timer: Option<(TimerId, usize)>,
}

impl Marquee {
    /// A gesture pressed at node-local `at` with the view scrolled to `offset`.
    pub(crate) fn new(at: Point, offset: i32, base: BTreeSet<usize>) -> Marquee {
        Marquee {
            origin: Point::new(at.x, at.y.saturating_add(offset)),
            pointer: at,
            base,
            active: false,
            timer: None,
        }
    }

    /// Whether the rectangle shows.
    pub(crate) fn is_active(&self) -> bool {
        self.active
    }

    /// The rectangle in content coordinates at scroll `offset`.
    pub(crate) fn rect(&self, offset: i32) -> Rect {
        let y = self.pointer.y.saturating_add(offset);
        Rect::new(
            self.origin.x.min(self.pointer.x),
            self.origin.y.min(y),
            self.origin.x.max(self.pointer.x),
            self.origin.y.max(y),
        )
    }

    /// The selection the rectangle makes over the base it started from.
    fn selection(&self, state: &State, viewport: &Viewport, dpi: u32) -> BTreeSet<usize> {
        let hits = layout::items_in(
            // Inclusive of the pointer's pixel, as painted, so a perfectly
            // straight drag still selects what it crosses.
            inclusive(self.rect(state.offset)),
            viewport.columns,
            state.metrics(dpi),
            state.len(),
        );
        let len = state.len();
        let mut next: BTreeSet<usize> = self.base.range(..len).copied().collect();
        for item in hits {
            if !next.remove(&item) {
                next.insert(item);
            }
        }
        next
    }
}

/// How far one auto-scroll step moves for a pointer at node-local `y` over a
/// viewport `height` px tall: nothing inside it, else the overshoot, between
/// an eighth of a row and a whole row.
pub(crate) fn scroll_step(y: i32, height: i32, stride: i32) -> i32 {
    let stride = stride.max(1);
    let floor = (stride / 8).max(1);
    if y < 0 {
        -(y.saturating_neg().clamp(floor, stride))
    } else if y >= height {
        (y - height + 1).clamp(floor, stride)
    } else {
        0
    }
}

/// Starts a gesture at node-local `at`. Ctrl keeps the selection to toggle
/// against; otherwise the press has already cleared it.
pub(super) fn begin<M: 'static>(cx: &Rc<Ctx<M>>, at: Point, ctrl: bool) {
    // A press whose release never arrived must not leak its timer.
    end(cx);
    let timer = cx.ui.set_timer(SCROLL_MILLIS);
    let timer = (timer.0 != 0).then(|| {
        let listener = Rc::clone(cx);
        let token = cx.ui.add_timer_listener(move |fired| {
            if fired == timer {
                tick(&listener)
            } else {
                None
            }
        });
        (timer, token)
    });
    let mut state = cx.state.borrow_mut();
    let base = if ctrl {
        state.selected.clone()
    } else {
        BTreeSet::new()
    };
    let mut marquee = Marquee::new(at, state.offset, base);
    marquee.timer = timer;
    state.marquee = Some(marquee);
    drop(state);
    cx.ui.set_capture(cx.id);
}

/// Follows the pointer to node-local `at`. Returns `None` when no gesture is
/// under way, else the selection message (if the selection changed).
pub(super) fn drag<M: 'static>(cx: &Ctx<M>, at: Point) -> Option<Option<M>> {
    let dpi = cx.ui.dpi();
    let timed = {
        let mut state = cx.state.borrow_mut();
        let offset = state.offset;
        let marquee = state.marquee.as_mut()?;
        marquee.pointer = at;
        if !marquee.active {
            let press = Point::new(marquee.origin.x, marquee.origin.y - offset);
            marquee.active = press::dragged(press, at, dpi);
        }
        if !marquee.active {
            return Some(None);
        }
        marquee.timer.is_some()
    };
    // The timer paces the auto-scroll, so its speed does not depend on how
    // often the pointer reports; without one, each move scrolls instead.
    Some(step(cx, dpi, !timed))
}

/// `rect` grown by a pixel right and down, so it includes the pixels its
/// right and bottom edges sit on.
fn inclusive(rect: Rect) -> Rect {
    Rect::new(
        rect.left,
        rect.top,
        rect.right.saturating_add(1),
        rect.bottom.saturating_add(1),
    )
}

/// One auto-scroll tick: scrolls while the pointer is outside the viewport.
fn tick<M: 'static>(cx: &Ctx<M>) -> Option<M> {
    let active = cx
        .state
        .borrow()
        .marquee
        .as_ref()
        .is_some_and(Marquee::is_active);
    if active {
        step(cx, cx.ui.dpi(), true)
    } else {
        None
    }
}

/// Scrolls one step toward the pointer when `scroll`, reselects and repaints.
fn step<M: 'static>(cx: &Ctx<M>, dpi: u32, scroll: bool) -> Option<M> {
    let before = selection_snapshot(&cx.state);
    {
        let bounds = cx.ui.bounds(cx.id);
        let mut state = cx.state.borrow_mut();
        let viewport = state.viewport(bounds, dpi);
        let stride = state.metrics(dpi).stride_y();
        let pointer = state.marquee.as_ref()?.pointer;
        let delta = if scroll {
            scroll_step(pointer.y, viewport.height, stride)
        } else {
            0
        };
        state.offset = state.offset.saturating_add(delta);
        state.clamp_offset(bounds, dpi);
        let next = state.marquee.as_ref()?.selection(&state, &viewport, dpi);
        state.selected = next;
    }
    cx.ui.invalidate(cx.id);
    cx.ui.invalidate(cx.bar.id());
    emit_changed(&cx.mappers, &cx.state, before)
}

/// Ends the gesture, if one is under way, keeping the selection it made.
pub(super) fn end<M: 'static>(cx: &Ctx<M>) {
    let Some(marquee) = cx.state.borrow_mut().marquee.take() else {
        return;
    };
    if let Some((timer, token)) = marquee.timer {
        cx.ui.remove_timer_listener(token);
        cx.ui.kill_timer(timer);
    }
    cx.ui.invalidate(cx.id);
}
