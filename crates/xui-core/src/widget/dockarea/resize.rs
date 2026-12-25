#![forbid(unsafe_code)]

//! What resizes: the border of a floating panel, the divider between a side
//! and the middle, and the divider between two docked panels.

use super::geometry::{BORDER, MIN_FLOAT};
use super::shared::{Borders, Drag, Shared};
use super::state::{DockLength, DockSide, DockState};
use crate::backend::{Canvas, Cursor, Event};
use crate::geometry::{Point, Rect, Size};
use crate::message::MouseButton;
use crate::theme::{Theme, look};
use crate::units::Dip;
use crate::widget::popup;

/// How far from a corner a border resizes both ways.
const CORNER: Dip = Dip(14.0);

/// Paints a panel's frame, which shows around and under its content.
pub(super) fn paint_frame(canvas: &mut dyn Canvas, floating: bool, theme: Theme) {
    if floating {
        let bounds = canvas.bounds();
        canvas.fill_rect(bounds, theme.background);
        canvas.stroke_rect(bounds, popup::border(theme), 1.0);
    } else {
        look::backdrop(canvas, theme.background);
    }
}

/// Paints a divider: a hairline along its middle.
pub(super) fn paint_divider(canvas: &mut dyn Canvas, theme: Theme) {
    look::backdrop(canvas, theme.background);
    let bounds = canvas.bounds();
    let (from, to) = if bounds.width() < bounds.height() {
        let x = bounds.left + bounds.width() / 2;
        (Point::new(x, bounds.top), Point::new(x, bounds.bottom))
    } else {
        let y = bounds.top + bounds.height() / 2;
        (Point::new(bounds.left, y), Point::new(bounds.right, y))
    };
    canvas.draw_line(from, to, theme.border, 1.0);
}

/// The borders at `(x, y)` of a floating frame of `size`.
fn borders_at(size: Size, x: i32, y: i32, dpi: u32) -> Borders {
    let border = BORDER.to_px(dpi).value();
    let corner = CORNER.to_px(dpi).value();
    let (right, bottom) = (size.width - 1 - x, size.height - 1 - y);
    if x.min(right).min(y).min(bottom) >= border {
        return Borders::default();
    }
    let reach = |own: i32, across: bool| own < if across { corner } else { border };
    let upright = x.min(right) < border;
    let level = y.min(bottom) < border;
    Borders {
        left: reach(x, level),
        right: reach(right, level),
        top: reach(y, upright),
        bottom: reach(bottom, upright),
    }
}

/// The pointer shape that says what `borders` resize.
fn cursor(borders: Borders) -> Cursor {
    let Borders {
        left,
        top,
        right,
        bottom,
    } = borders;
    match (left || right, top || bottom) {
        (true, true) if left == top => Cursor::SizeNwSe,
        (true, true) => Cursor::SizeNeSw,
        (true, false) => Cursor::SizeHorizontal,
        (false, true) => Cursor::SizeVertical,
        (false, false) => Cursor::Default,
    }
}

/// `frame` with `borders` moved by `(dx, dy)`, inside `room` and no smaller
/// than `min`.
fn stretched(frame: Rect, borders: Borders, by: Point, room: Rect, min: Size) -> Rect {
    let mut rect = frame;
    if borders.left {
        rect.left = (frame.left + by.x)
            .min(frame.right - min.width)
            .max(room.left);
    } else if borders.right {
        rect.right = (frame.right + by.x)
            .max(frame.left + min.width)
            .min(room.right);
    }
    if borders.top {
        rect.top = (frame.top + by.y)
            .min(frame.bottom - min.height)
            .max(room.top);
    } else if borders.bottom {
        rect.bottom = (frame.bottom + by.y)
            .max(frame.top + min.height)
            .min(room.bottom);
    }
    rect
}

/// Handles input on the frame of `panel`: only a floating panel's border is
/// not covered by its caption and content.
pub(super) fn frame_event<M: 'static>(s: &Shared<M>, panel: usize, event: &Event) -> Option<M> {
    if s.ui.is_design_mode() && event.is_input() {
        return None;
    }
    let node = s.panels.borrow().get(panel)?.frame;
    let at = s.at(panel)?;
    if !s.state.borrow().panels[at].floating {
        return None;
    }
    if matches!(event, Event::Moved) {
        s.window_moved(panel);
        return None;
    }
    let borders = |x, y| borders_at(s.ui.bounds(node).size(), x, y, s.ui.dpi());
    match *event {
        Event::MouseDown {
            x,
            y,
            button: MouseButton::Left,
            ..
        } => {
            let drag = Drag::Resize {
                start: s.point(node, x, y),
                frame: s.frame(panel)?,
                borders: borders(x, y),
            };
            s.start_drag(node, drag);
        }
        Event::MouseMove { x, y, .. } => {
            let resized = match &*s.drag.borrow() {
                Some(Drag::Resize {
                    start,
                    frame,
                    borders,
                }) => {
                    let to = s.point(node, x, y);
                    let by = Point::new(to.x - start.x, to.y - start.y);
                    let px = |value: Dip| value.to_px(s.ui.dpi()).value();
                    let min = Size::new(px(MIN_FLOAT.0), px(MIN_FLOAT.1));
                    let room = s.with_space(|space| space.room());
                    Some(stretched(*frame, *borders, by, room, min))
                }
                _ => None,
            };
            let Some(rect) = resized else {
                s.ui.set_cursor(node, cursor(borders(x, y)));
                return None;
            };
            s.state.borrow_mut().panels[at].float =
                [rect.left, rect.top, rect.width(), rect.height()].map(|px| s.dip(px));
            s.relayout(false);
        }
        _ => return ended(s, event),
    }
    None
}

/// Handles input on the divider between `side` and the middle.
pub(super) fn edge_event<M: 'static>(s: &Shared<M>, side: DockSide, event: &Event) -> Option<M> {
    if s.ui.is_design_mode() && event.is_input() {
        return None;
    }
    let node = s.edges[side.index()];
    match *event {
        Event::MouseDown {
            x,
            y,
            button: MouseButton::Left,
            ..
        } => {
            let strip = s.placed.borrow().strips[side.index()]?;
            let extent = if side.stacks_down() {
                strip.width()
            } else {
                strip.height()
            };
            let start = s.point(node, x, y);
            s.start_drag(node, Drag::Extent { start, extent });
        }
        Event::MouseMove { x, y, .. } => {
            let (start, extent) = match &*s.drag.borrow() {
                Some(Drag::Extent { start, extent }) => (*start, *extent),
                _ => return None,
            };
            let to = s.point(node, x, y);
            let wider = match side {
                DockSide::Left => to.x - start.x,
                DockSide::Right => start.x - to.x,
                DockSide::Top => to.y - start.y,
                DockSide::Bottom => start.y - to.y,
            };
            set_extent(s, side, extent + wider);
        }
        _ => return ended(s, event),
    }
    None
}

/// Makes `side` reach `extent` pixels into the area, or as far as there is
/// room for.
fn set_extent<M: 'static>(s: &Shared<M>, side: DockSide, extent: i32) {
    let index = side.index();
    s.state.borrow_mut().extents[index] = Some(s.dip(extent.max(0)));
    s.relayout(false);
    // What the user sees is what is kept, so dragging past the limit leaves no
    // hidden width that shows up in a larger window.
    if let Some(strip) = s.placed.borrow().strips[index] {
        let got = if side.stacks_down() {
            strip.width()
        } else {
            strip.height()
        };
        s.state.borrow_mut().extents[index] = Some(s.dip(got));
    }
}

/// Handles input on the divider after `panel`.
pub(super) fn gap_event<M: 'static>(s: &Shared<M>, panel: usize, event: &Event) -> Option<M> {
    if s.ui.is_design_mode() && event.is_input() {
        return None;
    }
    let node = s.panels.borrow().get(panel)?.gap;
    let at = s.at(panel)?;
    let down = s.state.borrow().panels[at].side.stacks_down();
    match *event {
        Event::MouseDown {
            x,
            y,
            button: MouseButton::Left,
            ..
        } => {
            let start = s.point(node, x, y);
            let lengths = lengths(s, at, down);
            s.start_drag(node, Drag::Length { start, lengths });
        }
        Event::MouseMove { x, y, .. } => {
            let (start, lengths) = match &*s.drag.borrow() {
                Some(Drag::Length { start, lengths }) => (*start, lengths.clone()),
                _ => return None,
            };
            let to = s.point(node, x, y);
            let by = if down { to.y - start.y } else { to.x - start.x };
            set_lengths(s, at, lengths, by);
        }
        _ => return ended(s, event),
    }
    None
}

/// The lengths of the panels docked with panel `at`.
fn lengths<M: 'static>(s: &Shared<M>, at: usize, down: bool) -> Vec<(usize, i32)> {
    let state = s.state.borrow();
    let placed = s.placed.borrow();
    state
        .docked(state.panels[at].side)
        .filter_map(|at| {
            let frame = placed.frames.get(at).copied().flatten()?;
            Some((at, if down { frame.height() } else { frame.width() }))
        })
        .collect()
}

/// Gives panel `at` `by` pixels of the one after it, from what they had.
fn set_lengths<M: 'static>(s: &Shared<M>, at: usize, mut lengths: Vec<(usize, i32)>, by: i32) {
    let Some(first) = lengths.iter().position(|(panel, _)| *panel == at) else {
        return;
    };
    let Some(&(_, after)) = lengths.get(first + 1) else {
        return;
    };
    let min = s.with_space(|space| space.min_length());
    let before = lengths[first].1;
    // A window too short for the minimums leaves nothing to give either way.
    let by = by.max((min - before).min(0)).min((after - min).max(0));
    lengths[first].1 += by;
    lengths[first + 1].1 -= by;
    {
        let mut state = s.state.borrow_mut();
        let weight = |state: &DockState, panel: usize| match state.panels[panel].length {
            DockLength::Fill(weight) => Some(f64::from(weight)),
            _ => None,
        };
        // The panels that share the rest go on doing so, with the weight they
        // have together: a panel that joins them later still gets its part.
        let filling = lengths
            .iter()
            .filter_map(|&(panel, length)| Some((weight(&state, panel)?, f64::from(length))));
        let (count, weights, pixels) = filling
            .fold((0.0, 0.0, 0.0), |(count, w, p), (weight, length)| {
                (count + 1.0, w + weight, p + length)
            });
        // Weights that are next to nothing, or endless, cannot be divided.
        let weights = if (1.0e-3..=1.0e6).contains(&weights) {
            weights
        } else {
            count
        };
        for (panel, length) in lengths {
            state.panels[panel].length = if weight(&state, panel).is_some() {
                DockLength::Fill((f64::from(length) * weights / f64::max(pixels, 1.0)) as f32)
            } else {
                DockLength::Fixed(s.dip(length))
            };
        }
    }
    s.relayout(false);
}

/// Ends a resize on the button's release, which is a change, or on a lost
/// capture, which keeps what was reached.
fn ended<M: 'static>(s: &Shared<M>, event: &Event) -> Option<M> {
    match event {
        Event::MouseUp {
            button: MouseButton::Left,
            ..
        }
        | Event::CaptureChanged => {
            s.end_drag()?;
            s.changed(&s.before.borrow())
        }
        _ => None,
    }
}

/// The pointer shape over the divider `node` of something that is resized
/// across when `across`.
pub(super) fn divider_cursor(across: bool) -> Cursor {
    if across {
        Cursor::SizeHorizontal
    } else {
        Cursor::SizeVertical
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pointer_shows_which_way_each_part_of_the_border_resizes() {
        let shape = |x, y| cursor(borders_at(Size::new(200, 100), x, y, 96));
        for (at, expected) in [
            ((0, 0), Cursor::SizeNwSe),
            ((199, 99), Cursor::SizeNwSe),
            ((199, 0), Cursor::SizeNeSw),
            ((0, 99), Cursor::SizeNeSw),
            ((0, 50), Cursor::SizeHorizontal),
            ((199, 50), Cursor::SizeHorizontal),
            ((100, 0), Cursor::SizeVertical),
            ((100, 99), Cursor::SizeVertical),
            ((100, 50), Cursor::Default),
        ] {
            assert_eq!(shape(at.0, at.1), expected, "{at:?}");
        }
    }
}
