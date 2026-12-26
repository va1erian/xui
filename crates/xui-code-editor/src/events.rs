#![forbid(unsafe_code)]

//! The editor's event mapper: pointer and keyboard input to caret, selection,
//! scrolling and edits.
//!
//! The mapper is generic over the app's message type for the [`Ui`] it needs to
//! measure, focus and repaint; the widget wraps it and raises `on_change`,
//! `on_gutter_click` and the symbol click mappers.

use xui_core::app::Ui;
use xui_core::backend::{Event, WidgetId};
use xui_core::geometry::{Point, Rect};
use xui_core::message::MouseButton;

use crate::completing;
use crate::edit;
use crate::metrics::{CELL_PROBE, Metrics, Viewport};
use crate::state::{EditorState, Effect};

mod keys;
mod link;
mod pointer;
mod scrolling;
mod symbol;
#[cfg(test)]
mod tests;
mod wheel;

pub(crate) use link::{Link, link_range};
pub(crate) use scrolling::ensure_visible;
pub(crate) use symbol::{Gesture, SymbolPress};

use keys::key_down;
use pointer::{mouse_move, mouse_press, press_popup};
use symbol::{ctrl_press, right_press};
use wheel::wheel;

/// What an event did, so the widget knows which of the app's mappers to call.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Outcome {
    /// Whether the text changed and `on_change` should fire.
    pub changed: bool,
    /// The line whose gutter was pressed, for `on_gutter_click`.
    pub gutter_line: Option<usize>,
    /// The symbol that was pressed, for the symbol click mappers.
    pub symbol: Option<SymbolPress>,
}

/// The metrics and viewport for the current bounds and buffer.
pub(crate) fn viewport<M: 'static>(ui: &Ui<M>, id: WidgetId, state: &EditorState) -> Viewport {
    let dpi = ui.dpi();
    let style = state.options.font.style(xui_core::Color::rgb(0, 0, 0));
    let measured = ui.measure_text(CELL_PROBE, &style, dpi);
    let line_count = state.buffer.line_count();
    let metrics = Metrics::new(measured, line_count, state.options.show_gutter, dpi);
    Viewport::split(
        // Events are node-local, so the viewport sits at the node's origin.
        Rect::from_size(ui.bounds(id).size()),
        metrics,
        line_count,
        state.buffer.max_line_cols(state.options.tab_width),
        dpi,
    )
}

/// Handles one event, returning `None` when it is not the editor's.
///
/// After an event that changed the text, the highlight cache is brought up to
/// date from the earliest line the edit touched.
pub(crate) fn handle<M: 'static>(
    state: &mut EditorState,
    ui: &Ui<M>,
    id: WidgetId,
    event: &Event,
) -> Option<Outcome> {
    let outcome = dispatch(state, ui, id, event);
    if outcome.is_some_and(|outcome| outcome.changed) {
        state.sync_highlight();
    }
    let link_changed = link::track(state, ui, id, event);
    outcome.or_else(|| link_changed.then(Outcome::default))
}

/// Dispatches one event to the editor's input rules.
fn dispatch<M: 'static>(
    state: &mut EditorState,
    ui: &Ui<M>,
    id: WidgetId,
    event: &Event,
) -> Option<Outcome> {
    match event {
        Event::SetFocus => {
            state.focused = true;
            state.reset_blink();
            Some(Outcome::default())
        }
        Event::KillFocus => {
            state.focused = false;
            state.view.dragging = false;
            completing::close(state);
            Some(Outcome::default())
        }
        Event::MouseDown {
            x,
            y,
            button: MouseButton::Left,
            modifiers,
        } => Some(
            press_popup(state, ui, id, *x, *y)
                .or_else(|| ctrl_press(state, ui, id, Point::new(*x, *y), *modifiers))
                .unwrap_or_else(|| mouse_press(state, ui, id, *x, *y, modifiers.shift, None)),
        ),
        Event::MouseDoubleClick {
            x,
            y,
            button: MouseButton::Left,
            modifiers,
        } => Some(
            press_popup(state, ui, id, *x, *y)
                .or_else(|| ctrl_press(state, ui, id, Point::new(*x, *y), *modifiers))
                .unwrap_or_else(|| mouse_press(state, ui, id, *x, *y, false, Some(2))),
        ),
        Event::MouseDown {
            x,
            y,
            button: MouseButton::Right,
            ..
        }
        | Event::MouseDoubleClick {
            x,
            y,
            button: MouseButton::Right,
            ..
        } => right_press(state, ui, id, Point::new(*x, *y)),
        Event::MouseMove { x, y, .. } => Some(mouse_move(state, ui, id, *x, *y)),
        Event::MouseUp {
            button: MouseButton::Left,
            ..
        } => {
            state.view.dragging = false;
            state.v_drag = None;
            state.h_drag = None;
            if state.captured {
                state.captured = false;
                state.effects.push(Effect::ReleaseCapture);
            }
            Some(Outcome::default())
        }
        Event::CaptureChanged => {
            state.view.dragging = false;
            state.v_drag = None;
            state.h_drag = None;
            state.captured = false;
            Some(Outcome::default())
        }
        Event::MouseWheel {
            delta,
            horizontal,
            modifiers,
            x,
            y,
        } => {
            if !*horizontal && completing::wheel(state, ui, id, *x, *y, *delta) {
                return Some(Outcome::default());
            }
            Some(wheel(state, ui, id, *delta, *horizontal, modifiers.shift))
        }
        Event::KeyDown {
            key,
            modifiers,
            system,
            ..
        } if !*system => {
            if !state.focused {
                return None;
            }
            key_down(state, ui, id, *key, modifiers.ctrl, modifiers.shift)
        }
        Event::Char(character) if state.focused => {
            if character.is_control() {
                return None;
            }
            edit::type_char(
                &mut state.buffer,
                &mut state.view,
                &state.options,
                *character,
            );
            completing::after_char(state, *character);
            finish_edit(state, ui, id);
            Some(Outcome {
                changed: true,
                ..Outcome::default()
            })
        }
        Event::Timer { .. } => {
            if state.focused {
                state.toggle_blink();
            }
            Some(Outcome::default())
        }
        Event::Resize { .. } => {
            ensure_visible(state, ui, id);
            Some(Outcome::default())
        }
        _ => None,
    }
}

/// Resets the blink and scrolls the caret into view after an edit or move.
fn finish_edit<M: 'static>(state: &mut EditorState, ui: &Ui<M>, id: WidgetId) {
    state.reset_blink();
    ensure_visible(state, ui, id);
}
