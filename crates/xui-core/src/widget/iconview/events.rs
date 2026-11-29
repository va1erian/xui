#![forbid(unsafe_code)]

//! The icon view's event mapper: pointer and wheel input to selection, focus,
//! scrolling and the app's `Msg`; keyboard input is handled in
//! [`keyboard`](super::keyboard) and the rubber band in
//! [`marquee`](super::marquee).

use std::cell::RefCell;
use std::rc::Rc;

use super::Mappers;
use super::keyboard::{apply_click, handle_key};
use super::layout;
use super::marquee;
use super::state::State;
use crate::app::Ui;
use crate::backend::{Event, WidgetId};
use crate::geometry::Point;
use crate::message::{Modifiers, MouseButton};
use crate::widget::SelectionMode;
use crate::widget::press::{self, PendingCollapse};
use crate::widget::scrollbar::ScrollBar;

/// Rows scrolled per wheel notch.
const WHEEL_ROWS: i32 = 3;

/// What every handler needs: the view's node, state, mappers and scrollbar.
pub(super) struct Ctx<M: 'static> {
    pub(super) ui: Ui<M>,
    pub(super) id: WidgetId,
    pub(super) state: Rc<RefCell<State>>,
    pub(super) mappers: Rc<Mappers<M>>,
    pub(super) bar: Rc<ScrollBar>,
}

/// Builds the event closure an [`IconView`](super::IconView) registers.
pub(crate) fn mapper<M: 'static>(
    ui: Ui<M>,
    id: WidgetId,
    state: Rc<RefCell<State>>,
    mappers: Rc<Mappers<M>>,
    bar: Rc<ScrollBar>,
) -> impl Fn(&Event) -> Option<M> + 'static {
    let cx = Rc::new(Ctx {
        ui,
        id,
        state,
        mappers,
        bar,
    });
    move |event| {
        let (ui, state, bar) = (&cx.ui, &cx.state, &cx.bar);
        // Focus and resize are handled even while disabled or designing.
        match event {
            Event::SetFocus => {
                state.borrow_mut().has_focus = true;
                ui.invalidate(id);
                return None;
            }
            Event::KillFocus => {
                state.borrow_mut().has_focus = false;
                ui.invalidate(id);
                return None;
            }
            Event::Resize { .. } => {
                let bounds = ui.bounds(id);
                let dpi = ui.dpi();
                super::bar::layout(ui, id, bar, &state.borrow());
                state.borrow_mut().clamp_offset(bounds, dpi);
                ui.invalidate(bar.id());
                return None;
            }
            Event::CaptureChanged => {
                // Another window (a drag-and-drop loop) took the pointer: the
                // press is a drag, so it never collapses the selection.
                state.borrow_mut().pending = None;
                marquee::end(&cx);
                return None;
            }
            _ => {}
        }
        // In design mode the editor handles input, not the widget.
        if (ui.is_design_mode() && event.is_input()) || !state.borrow().enabled {
            // A view disabled mid-gesture still lets go of the pointer.
            if let Event::MouseUp {
                button: MouseButton::Left,
                ..
            } = event
            {
                state.borrow_mut().pending = None;
                marquee::end(&cx);
                ui.release_capture();
            }
            return None;
        }
        handle(&cx, event)
    }
}

fn handle<M: 'static>(cx: &Rc<Ctx<M>>, event: &Event) -> Option<M> {
    let (ui, id, state) = (&cx.ui, cx.id, &cx.state);
    let dpi = ui.dpi();
    match event {
        Event::MouseDown {
            button: MouseButton::Left,
            x,
            y,
            modifiers,
        } => left_press(cx, Point::new(*x, *y), *modifiers, dpi),
        Event::MouseUp {
            button: MouseButton::Left,
            ..
        } => left_release(cx),
        Event::MouseDown {
            button: MouseButton::Right,
            x,
            y,
            ..
        } => right_click(cx, Point::new(*x, *y), dpi),
        Event::MouseDoubleClick {
            button: MouseButton::Left,
            x,
            y,
            ..
        } => {
            let index = hit(cx, *x, *y, dpi)?;
            cx.mappers
                .activate
                .borrow()
                .as_ref()
                .and_then(|activate| activate(index))
        }
        Event::MouseMove { x, y, .. } => {
            let at = Point::new(*x, *y);
            {
                let mut state = state.borrow_mut();
                if state
                    .pending
                    .is_some_and(|press| press::dragged(press.at, at, dpi))
                {
                    state.pending = None;
                }
            }
            update_hover(cx, *x, *y, dpi);
            marquee::drag(cx, at).flatten()
        }
        Event::MouseLeave => {
            if state.borrow_mut().hover.take().is_some() {
                ui.invalidate(id);
            }
            None
        }
        Event::MouseWheel {
            delta,
            horizontal: false,
            ..
        } => {
            wheel(cx, *delta, dpi);
            None
        }
        Event::KeyDown {
            key,
            modifiers,
            repeat,
            system,
        } if *repeat <= 1 && !*system => {
            handle_key(ui, id, state, &cx.mappers, &cx.bar, *key, *modifiers, dpi)
        }
        _ => None,
    }
}

/// A left press. On a tile: select it, except that a plain press inside a
/// multi-selection waits for the release (see [`PendingCollapse`]). On empty
/// space: clear the selection (Ctrl keeps it) and, in multi mode, start a
/// rubber band.
fn left_press<M: 'static>(cx: &Rc<Ctx<M>>, at: Point, modifiers: Modifiers, dpi: u32) -> Option<M> {
    let (ui, id, state) = (&cx.ui, cx.id, &cx.state);
    ui.focus(id);
    let before = selection_snapshot(state);
    match hit(cx, at.x, at.y, dpi) {
        Some(index) => {
            let deferred = {
                let bounds = ui.bounds(id);
                let mut state = state.borrow_mut();
                let pending =
                    PendingCollapse::for_press(state.mode, &state.selected, index, modifiers, at);
                match pending {
                    Some(_) => state.focused = Some(index),
                    None => apply_click(&mut state, index, modifiers),
                }
                state.pending = pending;
                state.has_focus = true;
                state.ensure_visible(index, bounds, dpi);
                pending.is_some()
            };
            if deferred {
                ui.set_capture(id);
            }
        }
        None => {
            let multi = state.borrow().mode == SelectionMode::Multi;
            if !(multi && modifiers.ctrl) {
                state.borrow_mut().clear();
            }
            if multi {
                marquee::begin(cx, at, modifiers.ctrl);
            }
        }
    }
    ui.invalidate(id);
    ui.invalidate(cx.bar.id());
    emit_changed(&cx.mappers, state, before)
}

/// A left release: finish a rubber band, or collapse a multi-selection to the
/// pressed tile when no drag came in between.
fn left_release<M: 'static>(cx: &Ctx<M>) -> Option<M> {
    let before = selection_snapshot(&cx.state);
    let collapsed = {
        let mut state = cx.state.borrow_mut();
        // A model that shrank under the press may have dropped the item.
        match state.pending.take() {
            Some(press) if press.item < state.len() => {
                state.set_single(press.item);
                true
            }
            _ => false,
        }
    };
    if collapsed {
        cx.ui.invalidate(cx.id);
    }
    marquee::end(cx);
    // A press that took the pointer may have lost its pending collapse to a
    // drag, so release unconditionally. No state is borrowed: releasing may
    // deliver `CaptureChanged` at once.
    cx.ui.release_capture();
    emit_changed(&cx.mappers, &cx.state, before)
}

/// A right press: select an unselected tile first (XP behaviour) but report
/// only through `on_context`, carrying the tile (`None` on empty space) and the
/// node-local pointer position.
fn right_click<M: 'static>(cx: &Ctx<M>, at: Point, dpi: u32) -> Option<M> {
    let hit = hit(cx, at.x, at.y, dpi);
    let bounds = cx.ui.bounds(cx.id);
    let changed = {
        let mut state = cx.state.borrow_mut();
        match hit {
            Some(index) if !state.selected.contains(&index) => {
                state.set_single(index);
                state.ensure_visible(index, bounds, dpi);
                true
            }
            Some(index) => {
                state.focused = Some(index);
                false
            }
            None => false,
        }
    };
    if changed {
        cx.ui.invalidate(cx.id);
        cx.ui.invalidate(cx.bar.id());
    }
    cx.mappers
        .context
        .borrow()
        .as_ref()
        .and_then(|context| context(hit, at))
}

/// The tile at node-local `(x, y)`, or `None`.
fn hit<M: 'static>(cx: &Ctx<M>, x: i32, y: i32, dpi: u32) -> Option<usize> {
    let bounds = cx.ui.bounds(cx.id);
    let state = cx.state.borrow();
    let viewport = state.viewport(bounds, dpi);
    let metrics = state.metrics(dpi);
    layout::item_at(x, y + state.offset, viewport.columns, metrics, state.len())
}

fn update_hover<M: 'static>(cx: &Ctx<M>, x: i32, y: i32, dpi: u32) {
    let next = hit(cx, x, y, dpi);
    let changed = {
        let mut state = cx.state.borrow_mut();
        let changed = state.hover != next;
        state.hover = next;
        changed
    };
    if changed {
        cx.ui.invalidate(cx.id);
    }
}

fn wheel<M: 'static>(cx: &Ctx<M>, delta: i16, dpi: u32) {
    let bounds = cx.ui.bounds(cx.id);
    let mut state = cx.state.borrow_mut();
    let metrics = state.metrics(dpi);
    // A notch is 1 or 120 (`WHEEL_DELTA`), so scroll by its sign, not its size.
    let step = i64::from(delta.signum()) * WHEEL_ROWS as i64 * metrics.stride_y().max(1) as i64;
    let max = state.max_offset(bounds, dpi) as i64;
    let next = (state.offset as i64 - step).clamp(0, max) as i32;
    if next != state.offset {
        state.offset = next;
        drop(state);
        cx.ui.invalidate(cx.id);
        cx.ui.invalidate(cx.bar.id());
    }
}

/// The selection and primary item, to compare against after an input.
pub(super) type SelectionSnapshot = (Vec<usize>, Option<usize>);

/// Copies out what [`emit_changed`] compares.
pub(super) fn selection_snapshot(state: &RefCell<State>) -> SelectionSnapshot {
    let state = state.borrow();
    (state.selection(), state.primary())
}

/// Raises the selection message only when what its mapper reports changed
/// since `before`: the whole set for `on_selection`, the set or the primary
/// item for `on_select`.
pub(super) fn emit_changed<M: 'static>(
    mappers: &Mappers<M>,
    state: &Rc<RefCell<State>>,
    before: SelectionSnapshot,
) -> Option<M> {
    let now = selection_snapshot(state);
    let changed = if mappers.selection.borrow().is_some() {
        now.0 != before.0
    } else {
        now != before
    };
    if changed {
        emit_selection(mappers, state)
    } else {
        None
    }
}

/// Maps the current selection to the app's message. `on_selection` sees the
/// whole set; otherwise `on_select` sees the focused item. The state borrow is
/// released before the mapper runs, so a mapper may call back into the widget.
pub(super) fn emit_selection<M: 'static>(
    mappers: &Mappers<M>,
    state: &Rc<RefCell<State>>,
) -> Option<M> {
    let (rows, primary) = selection_snapshot(state);
    if let Some(selection) = mappers.selection.borrow().as_ref() {
        return selection(&rows);
    }
    primary.and_then(|item| {
        mappers
            .select
            .borrow()
            .as_ref()
            .and_then(|select| select(item))
    })
}
