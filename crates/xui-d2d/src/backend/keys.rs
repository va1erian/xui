#![forbid(unsafe_code)]

//! Keyboard input: key presses, typed characters and Tab traversal.
//!
//! Windows' virtual-key codes are the portable [`Key`] codes, so a press maps
//! straight through.

use std::cell::Cell;

use windows::Win32::UI::WindowsAndMessaging::WM_SYSKEYDOWN;
use xui_core::backend::{Event, WidgetId, WindowId};
use xui_core::message::{Key, Modifiers};

use super::Shared;
use crate::sys::window::{self, Msg};

impl Shared {
    /// Where keys go: the focused node of `window`, or no node.
    fn key_target(&self, window: WindowId) -> WidgetId {
        self.focus_holder(window).unwrap_or(WidgetId::NONE)
    }

    pub(super) fn key_down(&self, window: WindowId, msg: Msg, system: bool) -> Option<isize> {
        let key = Key::from_code(msg.wparam as u16);
        let modifiers = window::modifiers();
        if key == Key::ESCAPE && self.swallow_escape.get() {
            // The Esc that ended the lock, still held: its repeats stop here too.
            return Some(0);
        }
        self.swallow_escape.set(false);
        if key == Key::ESCAPE
            && self
                .locked
                .get()
                .is_some_and(|id| self.window_of(id) == Some(window))
        {
            self.unlock_pointer(true);
            self.swallow_escape.set(true);
            return Some(0);
        }
        if let Some(backwards) = traversal(key, modifiers) {
            let next = self.scene.borrow().tab_destination(
                window,
                self.focus_holder(window),
                backwards,
                self.client_of(window),
            );
            if let Some(next) = next {
                self.focus_node(next);
                return Some(0);
            }
        }
        let target = self.key_target(window);
        let event = Event::KeyDown {
            key,
            modifiers,
            repeat: repeat_of(msg),
            system,
        };
        // An unhandled system key (Alt+F4, Alt+Space) is left to Windows.
        let handled = self.deliver(window, target, &event);
        (handled || !system).then_some(0)
    }

    pub(super) fn key_up(&self, window: WindowId, msg: Msg, system: bool) -> Option<isize> {
        if Key::from_code(msg.wparam as u16) == Key::ESCAPE && self.swallow_escape.take() {
            return Some(0);
        }
        let event = Event::KeyUp {
            key: Key::from_code(msg.wparam as u16),
            modifiers: window::modifiers(),
            system,
        };
        let handled = self.deliver(window, self.key_target(window), &event);
        (handled || !system).then_some(0)
    }

    /// A `WM_CHAR` unit. A UTF-16 surrogate pair arrives as two messages, so
    /// the high half waits for its low half. Control characters are keys, not
    /// text.
    pub(super) fn character(&self, window: WindowId, unit: u16) {
        if unit == 0x1B && self.swallow_escape.get() {
            return;
        }
        let character = if (0xD800..0xDC00).contains(&unit) {
            self.high_surrogate.set(unit);
            return;
        } else if (0xDC00..0xE000).contains(&unit) {
            let high = self.high_surrogate.replace(0);
            char::decode_utf16([high, unit]).next().and_then(Result::ok)
        } else {
            char::from_u32(u32::from(unit))
        };
        if let Some(character) = character.filter(|c| !c.is_control()) {
            self.deliver(window, self.key_target(window), &Event::Char(character));
        }
    }
}

/// Whether pressing `key` is Tab traversal, and if so whether it goes
/// backwards. Ctrl+Tab, Alt+Tab and Win+Tab are left to the widget.
fn traversal(key: Key, modifiers: Modifiers) -> Option<bool> {
    let held = modifiers.ctrl || modifiers.alt || modifiers.win;
    (key == Key::TAB && !held).then_some(modifiers.shift)
}

/// Whether the `WM_SYSCHAR` that `TranslateMessage` posted behind a system key
/// is to be swallowed: it is when the key was handled, or `DefWindowProc` beeps
/// for it. An unhandled one must reach it, which opens the system menu for
/// Alt+Space. A character that comes while its key is still being handled was
/// read by a loop the handler runs (a modal window), so the key was handled.
#[derive(Default)]
pub(super) struct SysChar(Cell<bool>);

impl SysChar {
    /// Notes that a key message is about to be handled.
    pub(super) fn before_key(&self, message: u32) {
        self.0.set(message == WM_SYSKEYDOWN);
    }

    /// Records the outcome of a key message, and returns it. Every key message
    /// replaces the last one's, as not every system key is followed by a
    /// character (Alt+F5, Alt alone).
    pub(super) fn after_key(&self, message: u32, result: Option<isize>) -> Option<isize> {
        self.0.set(message == WM_SYSKEYDOWN && result.is_some());
        result
    }

    /// The answer to a `WM_SYSCHAR`: `None` leaves it to Windows.
    pub(super) fn character(&self) -> Option<isize> {
        self.0.take().then_some(0)
    }
}

/// The portable repeat count: 1 for a fresh press, 2 for an auto-repeat. Windows
/// reports a count of 1 for each auto-repeated message, so the repeat is read
/// from bit 30 of `lparam` (the key was already down), as the software backend
/// reports it.
pub(super) fn repeat_of(msg: Msg) -> u16 {
    if msg.lparam & (1 << 30) != 0 { 2 } else { 1 }
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::WindowsAndMessaging::{WM_KEYDOWN, WM_SYSKEYUP};

    use super::*;

    #[test]
    fn only_tab_and_shift_tab_move_the_focus() {
        let none = Modifiers::NONE;
        assert_eq!(traversal(Key::TAB, none), Some(false));
        let shift = Modifiers {
            shift: true,
            ..none
        };
        assert_eq!(traversal(Key::TAB, shift), Some(true));
        for held in [
            Modifiers { ctrl: true, ..none },
            Modifiers { alt: true, ..none },
            Modifiers { win: true, ..none },
        ] {
            assert_eq!(traversal(Key::TAB, held), None, "{held:?}");
        }
        assert_eq!(traversal(Key::SPACE, none), None);
    }

    #[test]
    fn only_the_character_of_a_handled_system_key_is_swallowed() {
        let state = SysChar::default();
        assert_eq!(state.character(), None);
        assert_eq!(state.after_key(WM_SYSKEYDOWN, Some(0)), Some(0));
        assert_eq!(state.character(), Some(0));
        assert_eq!(state.character(), None, "once");
        assert_eq!(state.after_key(WM_SYSKEYDOWN, None), None);
        assert_eq!(state.character(), None, "Alt+Space reaches Windows");
    }

    #[test]
    fn a_character_read_while_its_key_is_handled_is_swallowed() {
        let state = SysChar::default();
        state.before_key(WM_SYSKEYDOWN);
        assert_eq!(state.character(), Some(0), "a modal loop in the handler");
        state.before_key(WM_KEYDOWN);
        assert_eq!(state.character(), None);
    }

    #[test]
    fn a_handled_key_without_a_character_leaves_nothing_behind() {
        let state = SysChar::default();
        for (message, result) in [
            (WM_SYSKEYDOWN, None),
            (WM_KEYDOWN, Some(0)),
            (WM_SYSKEYUP, Some(0)),
        ] {
            state.after_key(WM_SYSKEYDOWN, Some(0));
            state.after_key(message, result);
            assert_eq!(state.character(), None);
        }
    }
}
