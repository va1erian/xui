#![forbid(unsafe_code)]

//! Presses on a symbol the app asked to hear about: Ctrl+click and right click.

use xui_core::app::Ui;
use xui_core::backend::WidgetId;
use xui_core::geometry::Point;
use xui_core::message::Modifiers;

use crate::completing;
use crate::metrics::Viewport;
use crate::state::{EditorState, Effect};
use crate::text::symbol_range;

use super::link::is_ctrl_click;
use super::pointer::line_under;
use super::{Outcome, viewport};

/// Which of the app's symbol mappers a press is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Gesture {
    /// A left press with Ctrl held.
    CtrlClick,
    /// A right press.
    RightClick,
}

/// A press on a symbol.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SymbolPress {
    /// Which press it was.
    pub gesture: Gesture,
    /// The char offset the symbol starts at.
    pub start: usize,
    /// The char offset just past it.
    pub end: usize,
    /// The pointer, in node-local device pixels.
    pub position: Point,
}

/// Handles a left press that is a Ctrl+click on a symbol, when the app wants
/// those. `None` means the press is an ordinary one.
///
/// The press takes no capture and starts no drag: the app may move the caret in
/// response, and the next mouse move must not select from there.
pub(super) fn ctrl_press<M: 'static>(
    state: &mut EditorState,
    ui: &Ui<M>,
    id: WidgetId,
    position: Point,
    modifiers: Modifiers,
) -> Option<Outcome> {
    if !state.symbol_ctrl_clicks || !is_ctrl_click(modifiers) {
        return None;
    }
    let (start, end) = symbol_at(state, &viewport(ui, id, state), position)?;
    focus(state);
    Some(pressed(Gesture::CtrlClick, start, end, position))
}

/// Handles a right press, when the app wants those: it focuses the editor,
/// leaves the caret and selection alone and reports the symbol under it, if
/// any. `None` means the press is not the editor's.
pub(super) fn right_press<M: 'static>(
    state: &mut EditorState,
    ui: &Ui<M>,
    id: WidgetId,
    position: Point,
) -> Option<Outcome> {
    if !state.symbol_right_clicks {
        return None;
    }
    focus(state);
    if completing::over_popup(state, ui, id, position.x, position.y) {
        return Some(Outcome::default());
    }
    completing::close(state);
    Some(
        symbol_at(state, &viewport(ui, id, state), position)
            .map(|(start, end)| pressed(Gesture::RightClick, start, end, position))
            .unwrap_or_default(),
    )
}

fn focus(state: &mut EditorState) {
    state.effects.push(Effect::Focus);
    state.focused = true;
    state.reset_blink();
}

fn pressed(gesture: Gesture, start: usize, end: usize, position: Point) -> Outcome {
    Outcome {
        symbol: Some(SymbolPress {
            gesture,
            start,
            end,
            position,
        }),
        ..Outcome::default()
    }
}

/// The char range of the symbol drawn at `position`: `None` off the text, and
/// on whitespace, punctuation, a number or the blank after a line.
pub(super) fn symbol_at(
    state: &EditorState,
    layout: &Viewport,
    position: Point,
) -> Option<(usize, usize)> {
    if !layout.text.contains(position) {
        return None;
    }
    let first_line = layout.first_line(state.view.first_line, state.buffer.line_count());
    let line = line_under(state, layout, first_line, position.y)?;
    let column = layout
        .metrics
        .col_at(layout.text, position.x, state.view.first_col);
    let text = state.buffer.line_string(line);
    let (start, end) = symbol_range(&text, column, state.options.tab_width)?;
    let base = state.buffer.line_start(line);
    Some((base + start, base + end))
}
