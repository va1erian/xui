#![forbid(unsafe_code)]

//! Following the system's theme, until the app chooses its own.

use super::Core;
use crate::theme::Theme;

impl<M> Core<M> {
    /// Shows this app and its guests in `theme`, and repaints.
    pub(crate) fn show_theme(&self, theme: Theme) {
        self.adopt_theme(theme);
        self.repaint_theme(theme);
    }

    /// Records that the app chose its theme, so the system's no longer
    /// replaces it, here or in the guests, which show the host's.
    pub(crate) fn pin_theme(&self) {
        self.theme_pinned.set(true);
        for guest in self.guests() {
            guest.pin_theme();
        }
    }

    /// Whether the app chose its theme.
    pub(crate) fn theme_pinned(&self) -> bool {
        self.theme_pinned.get()
    }

    /// Takes the system's new `theme`, here and in the guests that follow
    /// it. Nothing happens in an app that chose its own, or already shows it.
    pub(crate) fn follow_system_theme(&self, theme: Theme) {
        if self.theme_pinned() || self.theme().get() == theme {
            return;
        }
        self.theme().set(theme);
        self.invalidate_layout();
        for guest in self.guests() {
            guest.follow_system_theme(theme);
        }
        self.repaint_theme(theme);
    }

    fn repaint_theme(&self, theme: Theme) {
        match self.place() {
            Some(place) => self.backend().invalidate(place.node()),
            None => self.backend().set_theme(self.window(), &theme),
        }
    }
}
