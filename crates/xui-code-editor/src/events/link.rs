#![forbid(unsafe_code)]

//! The symbol a Ctrl+click would report, which is drawn as a link while Ctrl is
//! held over it.

use xui_core::app::Ui;
use xui_core::backend::{Cursor, Event, WidgetId};
use xui_core::geometry::Point;
use xui_core::message::{Key, Modifiers};

use crate::metrics::Viewport;
use crate::popup::Layout;
use crate::state::{EditorState, Effect};

use super::symbol::symbol_at;
use super::viewport;

/// What the last events said about the pointer and the keys.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Link {
    /// Where the pointer is, while it is over the editor.
    pointer: Option<Point>,
    /// Whether the keys held make a left press a Ctrl+click.
    armed: bool,
    /// Whether the pointer was on a link after the last event.
    shown: bool,
}

/// Whether a left press with `modifiers` is a Ctrl+click. Shift keeps extending
/// the selection, and Ctrl+Alt is AltGr on many keyboards, so neither counts.
pub(super) fn is_ctrl_click(modifiers: Modifiers) -> bool {
    modifiers.ctrl && !modifiers.shift && !modifiers.alt
}

/// The char range to draw as a link, or `None`. It is worked out from the
/// pointer each time, so scrolling or editing the text cannot leave a stale one.
pub(crate) fn link_range(
    state: &EditorState,
    layout: &Viewport,
    dpi: u32,
) -> Option<(usize, usize)> {
    let dragging = state.captured || state.view.dragging;
    if !state.symbol_ctrl_clicks || !state.link.armed || dragging {
        return None;
    }
    let pointer = state.link.pointer?;
    let covered = state
        .completion
        .as_ref()
        .and_then(|popup| Layout::compute(state, popup, layout, dpi))
        .is_some_and(|popup| popup.contains(pointer.x, pointer.y));
    if covered {
        return None;
    }
    symbol_at(state, layout, pointer)
}

/// Follows the pointer and the keys through `event`, once it has been handled,
/// and keeps the pointer shape in step. Returns whether to repaint.
pub(super) fn track<M: 'static>(
    state: &mut EditorState,
    ui: &Ui<M>,
    id: WidgetId,
    event: &Event,
) -> bool {
    if !state.symbol_ctrl_clicks {
        return false;
    }
    let was_armed = state.link.armed;
    if let Some((x, y)) = event.position() {
        state.link.pointer = Some(Point::new(x, y));
    }
    match *event {
        Event::MouseLeave => state.link.pointer = None,
        // The keys may be released unseen once another node or another window
        // has the focus.
        Event::KillFocus | Event::Activate { active: false, .. } => state.link.armed = false,
        Event::MouseMove { modifiers, .. }
        | Event::MouseDown { modifiers, .. }
        | Event::MouseUp { modifiers, .. }
        | Event::MouseDoubleClick { modifiers, .. }
        | Event::MouseWheel { modifiers, .. } => state.link.armed = is_ctrl_click(modifiers),
        Event::KeyDown { key, modifiers, .. } => arm(state, key, modifiers, true),
        Event::KeyUp { key, modifiers, .. } => arm(state, key, modifiers, false),
        _ => {}
    }
    let shown = state.link.armed && link_range(state, &viewport(ui, id, state), ui.dpi()).is_some();
    let changed = shown != state.link.shown;
    if changed {
        state.link.shown = shown;
        let cursor = if shown { Cursor::Hand } else { Cursor::Text };
        state.effects.push(Effect::Cursor(cursor));
    }
    // `shown` is as of the last event, while the painter follows text the app
    // has changed since, so the keys alone can make the painted link stale.
    changed || state.link.armed != was_armed
}

/// Applies a key event. A backend may report the modifiers as they were before
/// the event, so the key that changed counts over them.
fn arm(state: &mut EditorState, key: Key, mut modifiers: Modifiers, down: bool) {
    match key {
        Key::CONTROL => modifiers.ctrl = down,
        Key::SHIFT => modifiers.shift = down,
        Key::MENU => modifiers.alt = down,
        _ => {}
    }
    state.link.armed = is_ctrl_click(modifiers);
}
