#![forbid(unsafe_code)]

//! Key presses: navigation, editing keys and shortcuts.

use xui_core::app::Ui;
use xui_core::backend::WidgetId;
use xui_core::message::Key;

use crate::completing;
use crate::edit;
use crate::state::EditorState;

use super::{Outcome, finish_edit, viewport};

/// Handles a navigation or editing key.
pub(super) fn key_down<M: 'static>(
    state: &mut EditorState,
    ui: &Ui<M>,
    id: WidgetId,
    key: Key,
    ctrl: bool,
    shift: bool,
) -> Option<Outcome> {
    // Not an editing key, so tapping it does not split a typing run's undo step.
    if key == Key::CONTROL {
        return None;
    }
    // An open completion popup (and Ctrl+Space) takes its keys first.
    if let Some(outcome) = completing::intercept_key(state, key, ctrl, shift) {
        finish_edit(state, ui, id);
        return Some(outcome);
    }
    let tab = state.options.tab_width;
    let layout = viewport(ui, id, state);
    let page = layout.visible_lines as i64;
    // Whether the text changed is read off the buffer afterwards, not assumed
    // per key: Backspace at the top or Delete at the end changes nothing, and
    // Tab indents without being an "edit key".
    let revision = state.buffer.revision();
    if key != Key::BACK && key != Key::DELETE {
        state.buffer.break_coalescing();
    }
    match key {
        Key::LEFT if ctrl => state.view.word_left(&state.buffer, shift),
        Key::LEFT => state.view.left(shift),
        Key::RIGHT if ctrl => state.view.word_right(&state.buffer, shift),
        Key::RIGHT => state.view.right(&state.buffer, shift),
        Key::UP => state.view.up(&state.buffer, tab, shift),
        Key::DOWN => state.view.down(&state.buffer, tab, shift),
        Key::HOME if ctrl => state.view.document_home(shift),
        Key::HOME => state.view.home(&state.buffer, shift),
        Key::END if ctrl => state.view.document_end(&state.buffer, shift),
        Key::END => state.view.end(&state.buffer, shift),
        Key::PAGE_UP => state.view.page(&state.buffer, tab, -page, shift),
        Key::PAGE_DOWN => state.view.page(&state.buffer, tab, page, shift),
        Key::BACK => {
            edit::backspace(&mut state.buffer, &mut state.view, &state.options);
        }
        Key::DELETE => {
            edit::delete_forward(&mut state.buffer, &mut state.view);
        }
        Key::RETURN => {
            edit::enter(&mut state.buffer, &mut state.view, &state.options);
        }
        Key::TAB if shift => {
            edit::outdent(&mut state.buffer, &mut state.view, &state.options);
        }
        Key::TAB => {
            edit::indent(&mut state.buffer, &mut state.view, &state.options);
        }
        Key::A if ctrl => state.view.select_all(&state.buffer),
        Key::C if ctrl => {
            edit::copy(&state.buffer, &state.view, state.clipboard.as_ref());
        }
        Key::X if ctrl => {
            edit::cut(&mut state.buffer, &mut state.view, state.clipboard.as_ref());
        }
        Key::V if ctrl => {
            edit::paste(&mut state.buffer, &mut state.view, state.clipboard.as_ref());
        }
        Key::Z if ctrl && shift => {
            edit::redo(&mut state.buffer, &mut state.view);
        }
        Key::Z if ctrl => {
            edit::undo(&mut state.buffer, &mut state.view);
        }
        Key::Y if ctrl => {
            edit::redo(&mut state.buffer, &mut state.view);
        }
        Key::ESCAPE => {
            state.view.collapse();
            state.view.dragging = false;
        }
        _ => return None,
    }
    completing::after_key(state, key, revision);
    let changed = state.buffer.revision() != revision;
    finish_edit(state, ui, id);
    Some(Outcome {
        changed,
        ..Outcome::default()
    })
}
