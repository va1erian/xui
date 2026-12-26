#![forbid(unsafe_code)]

//! Which keys are the notepad's own shortcuts.

use std::cell::Cell;

use xui_core::message::{Key, Modifiers};

use crate::app::Msg;

/// Maps a key to a shortcut, if it is one this app owns.
///
/// The editor is focused for most of the app's life, so a shortcut must be a key
/// the editor leaves unhandled: Ctrl/Cmd+N/O/S, Ctrl+Shift+S, Ctrl/Cmd+F/H,
/// F3/Shift+F3 and Escape while the find bar is open. On macOS the command key is
/// [`Modifiers::win`], so the Cmd forms of the editor's own Ctrl editing commands
/// are routed to it here too. Navigation keys raise [`Msg::RefreshStatus`] so the
/// caret readout follows, and are not consumed.
pub fn shortcut(
    key: Key,
    modifiers: Modifiers,
    dialog_open: &Cell<bool>,
    find_open: &Cell<bool>,
) -> Option<Msg> {
    if dialog_open.get() {
        return None;
    }
    if key == Key::F3 {
        return Some(if modifiers.shift {
            Msg::FindPrevious
        } else {
            Msg::FindNext
        });
    }
    if key == Key::ESCAPE && find_open.get() {
        return Some(Msg::CloseFind);
    }
    let command = modifiers.ctrl || modifiers.win;
    if command {
        match key {
            Key::N => return Some(Msg::New),
            Key::O => return Some(Msg::Open),
            Key::S if modifiers.shift => return Some(Msg::SaveAs),
            Key::S => return Some(Msg::Save),
            Key::F => return Some(Msg::Find),
            Key::H => return Some(Msg::Replace),
            _ => {}
        }
    }
    // On macOS Cmd is `win`; the editor only knows Ctrl, so the app routes the
    // Cmd forms. On Windows Ctrl is handled inside the editor and left alone.
    if modifiers.win && !modifiers.ctrl {
        match key {
            Key::C => return Some(Msg::Copy),
            Key::X => return Some(Msg::Cut),
            Key::V => return Some(Msg::Paste),
            Key::Z if modifiers.shift => return Some(Msg::Redo),
            Key::Z => return Some(Msg::Undo),
            Key::Y => return Some(Msg::Redo),
            Key::A => return Some(Msg::SelectAll),
            _ => {}
        }
    }
    if is_caret_key(key) {
        return Some(Msg::RefreshStatus);
    }
    None
}

/// Whether `key` moves the caret (and so changes the Ln/Col readout) without
/// changing the text.
fn is_caret_key(key: Key) -> bool {
    matches!(
        key,
        Key::LEFT
            | Key::RIGHT
            | Key::UP
            | Key::DOWN
            | Key::HOME
            | Key::END
            | Key::PAGE_UP
            | Key::PAGE_DOWN
            | Key::BACK
            | Key::DELETE
            | Key::RETURN
            | Key::TAB
    )
}
