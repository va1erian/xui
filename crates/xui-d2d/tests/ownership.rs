#![cfg(windows)]
// Reading a window's owner and sending it a system message are native calls;
// that is the one place this test needs `unsafe`, so it is confined to `win32`.

//! Native ownership of modal windows, and the system's colour change.
//!
//! No loop runs here. Run inside the sandbox (`scripts\sandbox\run.ps1`): the
//! windows are real.

use std::cell::RefCell;
use std::rc::Rc;

use xui_core::Theme;
use xui_core::backend::{Backend, Event, PlatformSpec, WidgetId, WindowId};
use xui_core::router::WidgetHost;
use xui_d2d::D2dBackend;

mod win32 {
    #![allow(unsafe_code)]

    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        GW_OWNER, GWL_STYLE, GetWindow, GetWindowLongPtrW, SendMessageW, WM_SETTINGCHANGE,
        WS_MINIMIZEBOX,
    };
    use windows::core::HSTRING;

    fn hwnd(raw: usize) -> HWND {
        HWND(raw as *mut _)
    }

    /// The owner of the window `raw`, or 0 when it has none.
    pub fn owner(raw: usize) -> usize {
        // SAFETY: a query on a window handle; it fails for a window with no
        // owner.
        unsafe { GetWindow(hwnd(raw), GW_OWNER) }.map_or(0, |owner| owner.0 as usize)
    }

    /// Whether the window `raw` has a minimise button.
    pub fn minimizable(raw: usize) -> bool {
        // SAFETY: a query on a window handle.
        let style = unsafe { GetWindowLongPtrW(hwnd(raw), GWL_STYLE) };
        style as u32 & WS_MINIMIZEBOX.0 != 0
    }

    /// Sends `raw` the `WM_SETTINGCHANGE` Windows broadcasts for `setting`.
    pub fn setting_changed(raw: usize, setting: Option<&str>) {
        let name = setting.map(HSTRING::from);
        let lparam = name.as_ref().map_or(0, |name| name.as_ptr() as isize);
        // SAFETY: `name` is NUL-terminated and outlives the call, which
        // returns only once the window has handled the message.
        unsafe {
            SendMessageW(
                hwnd(raw),
                WM_SETTINGCHANGE,
                Some(WPARAM(0)),
                Some(LPARAM(lparam)),
            )
        };
    }
}

fn open(backend: &D2dBackend, title: &str) -> (WindowId, usize) {
    let window = backend.open_window(&PlatformSpec::new(title)).unwrap();
    (window, raw(backend, window))
}

fn raw(backend: &D2dBackend, window: WindowId) -> usize {
    backend.native_window(window).expect("a live window").raw()
}

#[test]
fn a_modal_window_is_owned_natively_and_goes_with_its_owner() {
    let backend = D2dBackend::new();
    backend.init();
    let (owner, owner_hwnd) = open(&backend, "owner");
    let (_plain, plain_hwnd) = open(&backend, "plain");
    let modal = backend
        .open_modal_window(&PlatformSpec::new("modal"), owner)
        .unwrap();
    let nested = backend
        .open_modal_window(&PlatformSpec::new("nested"), modal)
        .unwrap();

    assert_eq!(win32::owner(plain_hwnd), 0, "a plain window is unowned");
    assert_eq!(win32::owner(raw(&backend, modal)), owner_hwnd);
    assert!(win32::minimizable(plain_hwnd));
    assert!(!win32::minimizable(raw(&backend, modal)));
    assert_eq!(win32::owner(raw(&backend, nested)), raw(&backend, modal));

    backend.close_window(owner);
    assert_eq!(backend.native_window(modal), None, "destroyed with it");
    assert_eq!(backend.native_window(nested), None);
}

#[derive(Default)]
struct Themes(RefCell<Vec<Theme>>);

impl WidgetHost for Themes {
    fn deliver(&self, _target: WidgetId, _event: &Event) -> bool {
        false
    }

    fn system_theme_changed(&self, theme: Theme) {
        self.0.borrow_mut().push(theme);
    }
}

#[test]
fn a_colour_change_reaches_the_host_and_other_settings_do_not() {
    let backend = D2dBackend::new();
    backend.init();
    // The primary window is not shown until its loop starts.
    let (window, hwnd) = open(&backend, "themes");
    let themes = Rc::new(Themes::default());
    backend.set_event_sink(window, Rc::clone(&themes) as Rc<dyn WidgetHost>);

    for other in [None, Some(""), Some("Immersive"), Some("intl")] {
        win32::setting_changed(hwnd, other);
    }
    assert!(themes.0.borrow().is_empty());

    win32::setting_changed(hwnd, Some("ImmersiveColorSet"));
    assert_eq!(*themes.0.borrow(), [backend.system_theme().unwrap()]);
    backend.close_window(window);
}
