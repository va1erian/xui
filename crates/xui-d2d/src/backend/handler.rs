#![forbid(unsafe_code)]

//! Decoding window messages into portable events.

use windows::Win32::UI::WindowsAndMessaging::{
    WM_ACTIVATE, WM_CAPTURECHANGED, WM_CHAR, WM_CLOSE, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED,
    WM_ERASEBKGND, WM_INPUT, WM_KEYDOWN, WM_KEYUP, WM_KILLFOCUS, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MBUTTONDBLCLK, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_MOVE, WM_NCLBUTTONDOWN, WM_NCMBUTTONDOWN, WM_NCRBUTTONDOWN, WM_PAINT,
    WM_RBUTTONDBLCLK, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETCURSOR, WM_SETTINGCHANGE, WM_SHOWWINDOW,
    WM_SIZE, WM_SYSCHAR, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER, WM_XBUTTONDBLCLK, WM_XBUTTONDOWN,
    WM_XBUTTONUP,
};
use xui_core::backend::{Event, WidgetId, WindowId};
use xui_core::message::{Modifiers, MouseButton};

use super::Shared;
use super::pane::Change;
use crate::sys::window::{self, Hwnd, Msg, WM_WAKE};
use crate::sys::{pane, settings};

/// `SIZE_MINIMIZED`, the `wparam` of a `WM_SIZE` for a minimised window.
const SIZE_MINIMIZED: usize = 1;
/// `WM_MOUSELEAVE` (0x02A3 in winuser.h), which the `windows` crate omits.
pub(super) const WM_MOUSELEAVE: u32 = 0x02A3;
/// `HTCLIENT`, the hit-test code of the client area.
pub(super) const HTCLIENT: isize = 1;

pub(super) fn low(value: isize) -> i32 {
    i32::from(value as u16 as i16)
}

pub(super) fn high(value: isize) -> i32 {
    i32::from((value >> 16) as u16 as i16)
}

enum Press {
    Down,
    Up,
    Double,
}

/// The button and press kind a mouse-button message reports.
fn button_of(msg: Msg) -> Option<(MouseButton, Press)> {
    let x_button = if (msg.wparam >> 16) & 0xFFFF == 1 {
        MouseButton::X1
    } else {
        MouseButton::X2
    };
    Some(match msg.id {
        WM_LBUTTONDOWN => (MouseButton::Left, Press::Down),
        WM_LBUTTONUP => (MouseButton::Left, Press::Up),
        WM_LBUTTONDBLCLK => (MouseButton::Left, Press::Double),
        WM_RBUTTONDOWN => (MouseButton::Right, Press::Down),
        WM_RBUTTONUP => (MouseButton::Right, Press::Up),
        WM_RBUTTONDBLCLK => (MouseButton::Right, Press::Double),
        WM_MBUTTONDOWN => (MouseButton::Middle, Press::Down),
        WM_MBUTTONUP => (MouseButton::Middle, Press::Up),
        WM_MBUTTONDBLCLK => (MouseButton::Middle, Press::Double),
        WM_XBUTTONDOWN => (x_button, Press::Down),
        WM_XBUTTONUP => (x_button, Press::Up),
        WM_XBUTTONDBLCLK => (x_button, Press::Double),
        _ => return None,
    })
}

/// The mouse-button event `msg` reports at `(x, y)`, if it is one.
pub(super) fn button_event(msg: Msg, x: i32, y: i32, modifiers: Modifiers) -> Option<Event> {
    let (button, press) = button_of(msg)?;
    Some(match press {
        Press::Down => Event::MouseDown {
            x,
            y,
            button,
            modifiers,
        },
        Press::Up => Event::MouseUp {
            x,
            y,
            button,
            modifiers,
        },
        Press::Double => Event::MouseDoubleClick {
            x,
            y,
            button,
            modifiers,
        },
    })
}

/// The wheel event `msg` reports at `(x, y)`.
pub(super) fn wheel_event(msg: Msg, x: i32, y: i32, modifiers: Modifiers) -> Event {
    Event::MouseWheel {
        delta: (msg.wparam >> 16) as u16 as i16,
        horizontal: msg.id == WM_MOUSEHWHEEL,
        x,
        y,
        modifiers,
    }
}

impl Shared {
    /// Handles one message of `window`; `None` leaves it to Windows.
    pub(super) fn handle(&self, window: WindowId, hwnd: Hwnd, msg: Msg) -> Option<isize> {
        if !self.windows.borrow().contains_key(&window.raw()) {
            return None;
        }
        let modifiers = window::modifiers();
        let (x, y) = (low(msg.lparam), high(msg.lparam));
        if let Some(event) = button_event(msg, x, y, modifiers) {
            self.pointer(window, event);
            return Some(0);
        }
        match msg.id {
            WM_ERASEBKGND => Some(1),
            WM_PAINT => {
                self.paint(window);
                Some(0)
            }
            WM_SIZE => self.on_size(window, hwnd, msg),
            WM_MOVE => {
                self.repin(window);
                self.on_move(window, hwnd);
                None
            }
            WM_SHOWWINDOW => {
                if let Some(state) = self.windows.borrow_mut().get_mut(&window.raw()) {
                    state.shown = msg.wparam != 0;
                }
                self.sync_panes(window, Change::Window);
                None
            }
            WM_DISPLAYCHANGE => {
                self.sync_panes(window, Change::Monitors);
                None
            }
            WM_DPICHANGED => self.on_dpi(window, hwnd, msg),
            WM_MOUSEMOVE => {
                self.track_leave(window, None, hwnd);
                self.pointer(window, Event::MouseMove { x, y, modifiers });
                Some(0)
            }
            WM_MOUSELEAVE => {
                self.parent_left(window, None, hwnd);
                Some(0)
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                // The wheel reports screen coordinates, and Windows may send it
                // to the window with the keyboard wherever the pointer is.
                let host = self.pane_at(window, x, y);
                let (x, y) = window::screen_to_client(hwnd, x, y);
                self.pointer_in(window, host, wheel_event(msg, x, y, modifiers));
                Some(0)
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                self.sys_char.before_key(msg.id);
                let result = self.key_down(window, msg, msg.id == WM_SYSKEYDOWN);
                self.sys_char.after_key(msg.id, result)
            }
            WM_KEYUP | WM_SYSKEYUP => {
                let result = self.key_up(window, msg, msg.id == WM_SYSKEYUP);
                self.sys_char.after_key(msg.id, result)
            }
            WM_SYSCHAR => self.sys_char.character(),
            WM_CHAR => {
                self.character(window, msg.wparam as u16);
                Some(0)
            }
            WM_SETCURSOR if low(msg.lparam) as isize == HTCLIENT => self.on_set_cursor(window),
            WM_TIMER => {
                let owner = self.timers.borrow().get(&msg.wparam).copied();
                if owner == Some(window.raw()) {
                    let id = xui_core::backend::TimerId(msg.wparam);
                    self.deliver(window, WidgetId::NONE, &Event::Timer { id });
                }
                Some(0)
            }
            WM_INPUT => {
                self.raw_motion(window, msg.lparam);
                // Windows wants `DefWindowProc` to clean up raw input.
                None
            }
            WM_KILLFOCUS => {
                self.swallow_escape.set(false);
                self.unlock_window(window, true);
                None
            }
            WM_ACTIVATE => {
                let active = msg.wparam & 0xFFFF != 0;
                if !active {
                    self.swallow_escape.set(false);
                    self.unlock_window(window, true);
                    self.deactivating.set(true);
                    self.dismiss_popup_focus(window);
                }
                let minimized = (msg.wparam >> 16) & 0xFFFF != 0;
                let event = Event::Activate { active, minimized };
                self.deliver(window, WidgetId::NONE, &event);
                // After the popup: whoever the focus went back to is told. The
                // keys released while the window is inactive go elsewhere.
                if let Some(holder) = self.focus_holder(window) {
                    self.deliver(window, holder, &event);
                }
                self.deactivating.set(false);
                None
            }
            WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN | WM_NCMBUTTONDOWN => {
                // The title bar and the borders are outside every popup.
                self.dismiss_popup_focus(window);
                None
            }
            WM_CAPTURECHANGED => {
                // Windows took the capture (a modal window, alt-tab, a disabled
                // owner) without the widget asking: tell it, or it would keep
                // every pointer event.
                let lost = self
                    .captured
                    .get()
                    .filter(|id| self.window_of(*id) == Some(window));
                if let Some(id) = lost {
                    self.captured.set(None);
                    self.deliver(window, id, &Event::CaptureChanged);
                }
                Some(0)
            }
            WM_SETTINGCHANGE => {
                if settings::is_color_change(msg.lparam) {
                    self.system_theme_changed(window);
                }
                None
            }
            WM_WAKE => {
                self.deliver(window, WidgetId::NONE, &Event::Wake);
                Some(0)
            }
            WM_CLOSE => self
                .deliver(window, WidgetId::NONE, &Event::Close)
                .then_some(0),
            WM_DESTROY => {
                // A window Windows destroyed on its own (an unhandled close) is
                // forgotten here, so a modal loop waiting on it ends.
                if self.release(window).is_some_and(|state| state.primary) {
                    window::post_quit(self.exit_code.get());
                }
                None
            }
            _ => None,
        }
    }

    /// The window moved: the panes stay where they are. A minimized one has a
    /// place nobody sees.
    fn on_move(&self, window: WindowId, hwnd: Hwnd) {
        if pane::is_minimized(hwnd) {
            return;
        }
        let origin = pane::client_origin(hwnd);
        if let Some(state) = self.windows.borrow_mut().get_mut(&window.raw()) {
            state.origin = origin;
            // Windows does not announce every way of being shown.
            state.shown |= pane::is_visible(hwnd);
        }
        self.sync_panes(window, Change::Window);
    }

    fn on_size(&self, window: WindowId, hwnd: Hwnd, msg: Msg) -> Option<isize> {
        if let Some(state) = self.windows.borrow_mut().get_mut(&window.raw()) {
            state.shown |= pane::is_visible(hwnd);
        }
        if msg.wparam == SIZE_MINIMIZED {
            self.sync_panes(window, Change::Window);
            return Some(0);
        }
        let (width, height) = (low(msg.lparam), high(msg.lparam));
        let target = {
            let mut windows = self.windows.borrow_mut();
            let state = windows.get_mut(&window.raw())?;
            state.size = (width, height);
            state.target.clone()
        };
        self.sync_panes(window, Change::Window);
        if let Some(target) = target
            && !target.resize(width, height)
            && let Some(state) = self.windows.borrow_mut().get_mut(&window.raw())
        {
            state.target = None;
        }
        self.repin(window);
        self.invalidate_window(window);
        self.deliver(window, WidgetId::NONE, &Event::Resize { width, height });
        Some(0)
    }

    fn on_dpi(&self, window: WindowId, hwnd: Hwnd, msg: Msg) -> Option<isize> {
        let dpi = ((msg.wparam >> 16) & 0xFFFF) as u32;
        if let Some(state) = self.windows.borrow_mut().get_mut(&window.raw()) {
            state.dpi = dpi;
        }
        self.reload_icon(window);
        let suggested = window::apply_suggested_rect(hwnd, msg)?;
        self.invalidate_window(window);
        self.deliver(
            window,
            WidgetId::NONE,
            &Event::DpiChanged { dpi, suggested },
        );
        Some(0)
    }

    pub(super) fn on_set_cursor(&self, window: WindowId) -> Option<isize> {
        if self
            .locked
            .get()
            .is_some_and(|id| self.window_of(id) == Some(window))
        {
            crate::sys::pointer_lock::hide_cursor();
            return Some(1);
        }
        let hover = self.windows.borrow().get(&window.raw())?.hover?;
        let cursor = self.scene.borrow().get(hover)?.cursor;
        window::set_cursor(cursor);
        Some(1)
    }

    /// Asks to be told when the pointer leaves `hwnd`, which shows `host`.
    pub(super) fn track_leave(&self, window: WindowId, host: Option<WidgetId>, hwnd: Hwnd) {
        if !self.set_tracking(window, host, true) {
            window::track_leave(hwnd);
        }
    }
}
