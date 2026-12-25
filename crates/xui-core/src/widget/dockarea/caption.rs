#![forbid(unsafe_code)]

//! A panel's caption: its title and close button, and the drag that floats
//! the panel, moves it and docks it.

use super::shared::{Drag, Shared};
use super::state::DockSide;
use crate::backend::{Canvas, Event, Rgba, TextStyle};
use crate::geometry::{Point, Rect};
use crate::icon::{Lucide, draw_icon};
use crate::message::{Key, MouseButton};
use crate::theme::{Theme, look};
use crate::units::Dip;
use crate::widget::ellipsis;

/// The space before the title.
const PADDING: Dip = Dip(8.0);
/// The design size of the title.
const TEXT: Dip = Dip(12.0);
/// The space around the close button's cross.
const CLOSE_PADDING: Dip = Dip(6.0);
/// How far the pointer moves before a press on a caption is a drag.
const THRESHOLD: Dip = Dip(4.0);
/// How far an arrow key moves a floating panel.
const ARROW_STEP: Dip = Dip(8.0);

/// The close button: a square at the right end of the caption `bounds`.
fn close_button(bounds: Rect) -> Rect {
    Rect::new(
        (bounds.right - bounds.height()).max(bounds.left),
        bounds.top,
        bounds.right,
        bounds.bottom,
    )
}

/// Paints the caption of `panel`, titled `title`.
pub(super) fn paint<M>(
    s: &Shared<M>,
    panel: usize,
    title: &str,
    canvas: &mut dyn Canvas,
    theme: Theme,
) {
    let bounds = canvas.bounds();
    let dpi = canvas.dpi();
    look::band(canvas, &theme);
    let close = close_button(bounds);
    let text = Rect::new(
        bounds.left + PADDING.to_px(dpi).value(),
        bounds.top,
        close.left,
        bounds.bottom,
    );
    let style = TextStyle::new(theme.text, TEXT).middle();
    let title = ellipsis::truncate(title, text.width(), &mut |text| {
        canvas.measure_text(text, &style).width
    });
    canvas.draw_text(&title, text, &style);
    let hovered = s.hover_close.get() == Some(panel);
    if hovered {
        canvas.fill_rect(close, theme.hover);
    }
    let color = if hovered {
        theme.text
    } else {
        theme.text_secondary
    };
    let cross = close.shrink(CLOSE_PADDING.to_px(dpi).value());
    draw_icon(canvas, Lucide::X, cross, color, dpi);
    if s.focused.get() == Some(panel) {
        canvas.stroke_rect(bounds.shrink(1), theme.border_focused, 1.0);
    }
}

/// Paints the place a panel would dock at.
pub(super) fn paint_preview(canvas: &mut dyn Canvas, theme: Theme) {
    let bounds = canvas.bounds();
    let accent = theme.accent;
    let veil = Rgba::with_alpha(accent.r, accent.g, accent.b, 0x50);
    canvas.fill_rect_rgba(bounds, veil);
    canvas.stroke_rect(bounds.shrink(1), accent, 2.0);
}

/// Handles input on the caption of `panel`.
pub(super) fn event<M: 'static>(s: &Shared<M>, panel: usize, event: &Event) -> Option<M> {
    if s.ui.is_design_mode() && event.is_input() {
        return None;
    }
    let node = s.panels.borrow().get(panel)?.caption;
    let on_close = |x: i32, y: i32| {
        let bounds = Rect::from_size(s.ui.bounds(node).size());
        close_button(bounds).contains(Point::new(x, y))
    };
    match *event {
        Event::MouseDown {
            x,
            y,
            button: MouseButton::Left,
            ..
        } => {
            let drag = if on_close(x, y) {
                Drag::Close
            } else {
                let start = s.point(node, x, y);
                let frame = s.frame(panel).unwrap_or_default();
                Drag::Move {
                    start,
                    grip: Point::new(start.x - frame.left, start.y - frame.top),
                    moving: false,
                    target: None,
                }
            };
            s.start_drag(node, drag);
        }
        Event::MouseMove { x, y, modifiers } => {
            hover(s, on_close(x, y).then_some(panel));
            // Ctrl keeps a panel afloat wherever it is dragged.
            move_to(s, panel, s.point(node, x, y), !modifiers.ctrl);
        }
        Event::MouseLeave => hover(s, None),
        Event::MouseUp {
            x,
            y,
            button: MouseButton::Left,
            ..
        } => return released(s, panel, on_close(x, y)),
        Event::MouseDoubleClick {
            x,
            y,
            button: MouseButton::Left,
            ..
        } if !on_close(x, y) => return toggle(s, panel),
        Event::CaptureChanged => cancel(s),
        Event::KeyDown { key, .. } => return key_down(s, panel, key),
        Event::SetFocus => focus(s, panel, true),
        Event::KillFocus => focus(s, panel, false),
        _ => {}
    }
    None
}

fn hover<M: 'static>(s: &Shared<M>, over: Option<usize>) {
    let before = s.hover_close.replace(over);
    if before != over {
        for panel in [before, over].into_iter().flatten() {
            s.ui.invalidate(s.panels.borrow()[panel].caption);
        }
    }
}

fn focus<M: 'static>(s: &Shared<M>, panel: usize, focused: bool) {
    s.focused.set(focused.then_some(panel));
    s.ui.invalidate(s.panels.borrow()[panel].caption);
}

/// The pointer moved to `point`: a pressed caption takes its panel along.
fn move_to<M: 'static>(s: &Shared<M>, panel: usize, point: Point, docks: bool) {
    let Some(at) = s.at(panel) else { return };
    let (mut hold, first) = match &*s.drag.borrow() {
        Some(Drag::Move {
            start,
            grip,
            moving,
            ..
        }) => {
            let away = (point.x - start.x).abs().max((point.y - start.y).abs());
            if !*moving && away < THRESHOLD.to_px(s.ui.dpi()).value() {
                return;
            }
            (*grip, !*moving)
        }
        _ => return,
    };
    if first {
        hold = lift(s, panel, at, hold);
    }
    let follow = || {
        let place = s.with_space(|space| {
            let [_, _, width, height] = s.state.borrow().panels[at].float;
            let left = s.dip(point.x - hold.x);
            let top = s.dip(point.y - hold.y);
            space.float_rect([left, top, width, height])
        });
        s.set_float_origin(at, place);
        s.relayout(false);
    };
    let detachable = s.detachable.get();
    follow();
    if detachable != s.detachable.get() {
        // The backend had no window for it, so it stays inside the area.
        follow();
    }

    let onto = docks
        .then(|| s.with_space(|space| space.drop_at(&s.state.borrow(), &s.placed.borrow(), point)))
        .flatten();
    if let Some(Drag::Move {
        grip,
        moving,
        target,
        ..
    }) = &mut *s.drag.borrow_mut()
    {
        (*grip, *moving, *target) = (hold, true, onto);
    }
    show_target(s, at, onto);
}

/// Takes `panel`, at `at` in the state, off its side for a drag that held it
/// at `grip`. Returns where the floating panel is held, which may be narrower
/// or lower than the docked one.
fn lift<M: 'static>(s: &Shared<M>, panel: usize, at: usize, grip: Point) -> Point {
    let docked = s.frame(panel).unwrap_or_default();
    let float = {
        let mut state = s.state.borrow_mut();
        state.panels[at].floating = true;
        state.panels[at].float
    };
    s.ui.raise(s.preview);
    // The preview lies over the panels now.
    s.raised.take();
    s.bring_to_front(panel);
    let width = s.with_space(|space| space.float_rect(float)).width();
    Point::new(grip.x * width / docked.width().max(1), grip.y)
}

/// Shows where panel `at` of the state would dock, or nothing.
fn show_target<M: 'static>(s: &Shared<M>, at: usize, target: Option<(DockSide, usize)>) {
    let place = target.and_then(|(side, index)| {
        let mut docked = s.state.borrow().clone();
        // Docking reorders the panels, so this one is found again by its key.
        let key = docked.panels[at].key.clone();
        s.dock(&mut docked, at, side, index);
        let at = docked.position(&key)?;
        s.with_space(|space| space.place(&docked)).frames[at]
    });
    if let Some(rect) = place {
        s.ui.apply_moves(&[(s.preview, rect)]);
    }
    s.ui.set_visible(s.preview, place.is_some());
}

/// The button was let go: a moved panel docks where the preview showed, a
/// held close button (still under the pointer when `on_close`) closes.
fn released<M: 'static>(s: &Shared<M>, panel: usize, on_close: bool) -> Option<M> {
    let at = s.at(panel)?;
    match s.end_drag()? {
        Drag::Move {
            moving: true,
            target,
            ..
        } => {
            if let Some((side, index)) = target {
                s.dock(&mut s.state.borrow_mut(), at, side, index);
                s.relayout(false);
                s.restack();
            }
            s.changed(&s.before.borrow())
        }
        Drag::Close if on_close => {
            s.state.borrow_mut().panels[at].open = false;
            s.hover_close.set(None);
            s.relayout(false);
            s.changed(&s.before.borrow())
        }
        _ => None,
    }
}

/// Goes back to the arrangement before the drag, if one is in progress.
pub(super) fn cancel<M: 'static>(s: &Shared<M>) {
    if let Some(Drag::Move { moving: true, .. }) = s.end_drag() {
        s.state.replace(s.before.borrow().clone());
        s.relayout(false);
        s.restack();
    }
}

/// Floats a docked panel, or docks a floating one where it was docked last.
fn toggle<M: 'static>(s: &Shared<M>, panel: usize) -> Option<M> {
    let at = s.at(panel)?;
    let before = s.state.borrow().clone();
    let floats = {
        let place = &mut s.state.borrow_mut().panels[at];
        place.floating = !place.floating;
        place.floating
    };
    s.relayout(false);
    if floats {
        s.bring_to_front(panel);
    } else {
        // Docked, it must not cover the ones that float.
        s.restack();
    }
    s.changed(&before)
}

/// Enter floats or docks the panel, the arrow keys move a floating one and Esc
/// gives up a drag.
fn key_down<M: 'static>(s: &Shared<M>, panel: usize, key: Key) -> Option<M> {
    if s.drag.borrow().is_some() {
        if key == Key::ESCAPE {
            cancel(s);
        }
        return None;
    }
    // A closed panel's caption may still have the keyboard.
    let frame = s.frame(panel)?;
    let step = ARROW_STEP.value();
    let (dx, dy) = match key {
        Key::RETURN => return toggle(s, panel),
        Key::LEFT => (-step, 0.0),
        Key::RIGHT => (step, 0.0),
        Key::UP => (0.0, -step),
        Key::DOWN => (0.0, step),
        _ => return None,
    };
    let at = s.at(panel)?;
    let [_, _, width, height] = {
        let state = s.state.borrow();
        if !state.panels[at].floating {
            return None;
        }
        state.panels[at].float
    };
    let before = s.state.borrow().clone();
    let left = Dip(s.dip(frame.left).value() + dx);
    let top = Dip(s.dip(frame.top).value() + dy);
    let place = s.with_space(|space| space.float_rect([left, top, width, height]));
    s.set_float_origin(at, place);
    s.relayout(false);
    s.changed(&before)
}
