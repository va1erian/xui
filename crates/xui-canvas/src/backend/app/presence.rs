#![forbid(unsafe_code)]

//! Whether the user is still with a window: the pointer leaving it and the
//! window being activated or deactivated, told to the nodes concerned.

use winit::window::WindowId as OsWindowId;

use xui_core::backend::{Event, WidgetId};

use super::App;

/// Where the pointer is, as far as one xui window was told. A node's native
/// child is an OS window of its own, so there may be several to be in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PointerPlace {
    /// Neither entering nor leaving was reported yet.
    #[default]
    Unknown,
    /// In this OS window: the xui window's own, or a native child of it.
    Inside(OsWindowId),
    /// In none of them.
    Outside,
}

impl App<'_> {
    /// The pointer entered `os`, the OS window of `raw` or a native child of it.
    pub(super) fn pointer_entered(&self, raw: u64, os: OsWindowId) {
        self.set_place(raw, PointerPlace::Inside(os));
    }

    /// The pointer left `os`, the OS window of `raw` or a native child of it.
    /// Between those two, the one it went to may have reported it first: then
    /// it is still in the window, and the hover stays.
    pub(super) fn pointer_left(&self, raw: u64, os: OsWindowId) {
        if matches!(self.place(raw), PointerPlace::Inside(now) if now != os) {
            return;
        }
        self.set_place(raw, PointerPlace::Outside);
        self.drop_hover_outside(raw);
        self.apply_cursor(raw, None);
    }

    /// Tells the hovered node of `raw` that the pointer left, if it is outside
    /// the window. A captured node hears nothing, so a drag survives leaving
    /// the window; as `winit` does not repeat the leave, this runs again on the
    /// release that ends the drag.
    pub(super) fn drop_hover_outside(&self, raw: u64) {
        let captured = self.shared.captured.borrow().is_some();
        if !captured && self.place(raw) == PointerPlace::Outside {
            self.set_hover(raw, Self::window_id(raw), None);
        }
    }

    /// The window `raw` was activated or deactivated. The window is told, then
    /// the node with the keyboard focus, which keeps it: the keys released
    /// meanwhile go elsewhere. Losing the activation closes a popup first, so
    /// the node told is the one the focus went back to.
    pub(super) fn activation_changed(&self, raw: u64, active: bool) {
        if !active {
            self.shared.unlock_pointer(true);
            self.dismiss_popup_focus(raw);
        }
        let minimized = self
            .window_handle(raw)
            .and_then(|window| window.is_minimized())
            .unwrap_or(false);
        let window = Self::window_id(raw);
        let event = Event::Activate { active, minimized };
        self.shared.deliver(window, WidgetId::NONE, &event);
        let holder = self
            .shared
            .windows
            .borrow()
            .get(&raw)
            .and_then(|state| state.focused);
        if let Some(holder) = holder {
            self.shared.deliver(window, holder, &event);
        }
    }

    fn place(&self, raw: u64) -> PointerPlace {
        self.shared
            .windows
            .borrow()
            .get(&raw)
            .map_or(PointerPlace::Unknown, |state| state.pointer)
    }

    fn set_place(&self, raw: u64, place: PointerPlace) {
        if let Some(state) = self.shared.windows.borrow_mut().get_mut(&raw) {
            state.pointer = place;
        }
    }
}

#[cfg(test)]
#[path = "presence_tests.rs"]
mod tests;
