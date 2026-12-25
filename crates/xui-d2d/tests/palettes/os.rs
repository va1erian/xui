#![allow(unsafe_code)]

//! Win32 calls on the windows under test, and looks at them.

use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{ClientToScreen, GetDC, GetPixel, ReleaseDC};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, GW_OWNER, GetForegroundWindow, GetParent, GetWindow, GetWindowRect,
    IsWindow, IsWindowVisible, MA_NOACTIVATE, PostMessageW, SW_MINIMIZE, SW_RESTORE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SendMessageW, SetWindowPos, ShowWindow,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE,
};
use windows::core::{HSTRING, PCWSTR, w};

pub type Rect = (i32, i32, i32, i32);

pub fn main_window(title: &str) -> HWND {
    // SAFETY: a lookup by a string that outlives the call.
    unsafe { FindWindowW(PCWSTR::null(), &HSTRING::from(title)) }.expect("the window")
}

/// The one window that `owner` owns for a detached panel.
pub fn palette(owner: HWND) -> Option<HWND> {
    palettes(owner).into_iter().next()
}

/// The windows that `owner` owns for detached panels.
pub fn palettes(owner: HWND) -> Vec<HWND> {
    let next = |after: Option<HWND>| {
        // SAFETY: a lookup that only reads; `after` is a window it found.
        unsafe { FindWindowExW(None, after, w!("xui_d2d_pane"), PCWSTR::null()) }.ok()
    };
    std::iter::successors(next(None), |hwnd| next(Some(*hwnd)))
        // SAFETY: a query on a window handle.
        .filter(|hwnd| unsafe { GetWindow(*hwnd, GW_OWNER) } == Ok(owner))
        .collect()
}

/// Where a window is on the screen, and whether it shows.
pub fn place(hwnd: HWND) -> (Rect, bool) {
    let mut r = RECT::default();
    // SAFETY: `r` is a valid out-pointer.
    let shown = unsafe {
        let _ = GetWindowRect(hwnd, &mut r);
        IsWindowVisible(hwnd).as_bool()
    };
    ((r.left, r.top, r.right, r.bottom), shown)
}

pub fn to_screen(hwnd: HWND, (x, y): (i32, i32)) -> (i32, i32) {
    let mut at = POINT { x, y };
    // SAFETY: `at` is a valid in/out pointer.
    let _ = unsafe { ClientToScreen(hwnd, &mut at) };
    (at.x, at.y)
}

pub fn move_to(hwnd: HWND, (x, y): (i32, i32)) {
    let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
    // SAFETY: a plain move of the test's own window.
    let _ = unsafe { SetWindowPos(hwnd, None, x, y, 0, 0, flags) };
}

pub fn resize(hwnd: HWND, (width, height): (i32, i32)) {
    let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
    // SAFETY: a plain resize of the test's own window.
    let _ = unsafe { SetWindowPos(hwnd, None, 0, 0, width, height, flags) };
}

pub fn minimize(hwnd: HWND, minimized: bool) {
    let command = if minimized { SW_MINIMIZE } else { SW_RESTORE };
    // SAFETY: a plain window call.
    let _ = unsafe { ShowWindow(hwnd, command) };
}

/// Whether a press on the palette would leave it inactive, which it is.
pub fn stays_inactive(palette: HWND) -> bool {
    // SAFETY: a query, and a message to a window of this thread that holds
    // no pointer.
    unsafe {
        GetForegroundWindow() != palette
            && SendMessageW(palette, WM_MOUSEACTIVATE, None, None).0 == MA_NOACTIVATE as isize
    }
}

/// Whether a raw window handle is still a window's, in `parent`.
pub fn is_child(raw: isize, parent: HWND) -> bool {
    let hwnd = HWND(raw as *mut _);
    // SAFETY: queries, which a handle that is no window's fails.
    unsafe { IsWindow(Some(hwnd)).as_bool() && GetParent(hwnd) == Ok(parent) }
}

/// Whether `parent` has a native surface of a node in it.
pub fn holds_surface(parent: HWND) -> bool {
    // SAFETY: a lookup that only reads.
    unsafe { FindWindowExW(Some(parent), None, w!("xui_d2d_surface"), PCWSTR::null()) }.is_ok()
}

fn post(hwnd: HWND, message: u32, (x, y): (i32, i32)) {
    let at = LPARAM(((y as isize) << 16) | (x as isize & 0xFFFF));
    // SAFETY: a post of a plain mouse message, which holds no pointer.
    let _ = unsafe { PostMessageW(Some(hwnd), message, WPARAM(0), at) };
}

pub fn click(hwnd: HWND, at: (i32, i32)) {
    post(hwnd, WM_LBUTTONDOWN, at);
    post(hwnd, WM_LBUTTONUP, at);
}

/// Presses `at` in `pressed` and drags through `path` in `main`, which has
/// the mouse from the press on.
pub fn drag(pressed: HWND, at: (i32, i32), main: HWND, path: &[(i32, i32)]) {
    post(pressed, WM_LBUTTONDOWN, at);
    for to in path {
        post(main, WM_MOUSEMOVE, *to);
    }
    post(main, WM_LBUTTONUP, path[path.len() - 1]);
}

/// The colour on the screen at a screen point.
pub fn pixel((x, y): (i32, i32)) -> u32 {
    // SAFETY: the screen's device context is released after the one read.
    unsafe {
        let screen = GetDC(None);
        let colour = GetPixel(screen, x, y).0;
        ReleaseDC(None, screen);
        colour
    }
}
