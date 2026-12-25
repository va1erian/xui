//! The windows of detached nodes: borderless, owned by the top-level window
//! they belong to, and never activated, so that one keeps the keyboard.

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL, MONITORINFO,
    MonitorFromRect,
};
use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows::Win32::UI::WindowsAndMessaging::{
    CS_DBLCLKS, CS_DROPSHADOW, GA_ROOT, GW_HWNDPREV, GWL_EXSTYLE, GetAncestor, GetForegroundWindow,
    GetWindow, HWND_TOP, IsIconic, IsWindowVisible, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SetForegroundWindow, SetParent,
    SetWindowLongPtrW, SetWindowPos, WS_CLIPCHILDREN, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
    WindowFromPoint,
};
use windows::core::w;
use xui_core::Rect;

use super::window::{self, Handler, Hwnd};

/// How much of a window's top edge has to be on a monitor for the user to be
/// able to drag it from there, and how far in from its corners.
const GRIP: (i32, i32) = (16, 16);

/// How many windows [`stack`] looks through: more than a desktop has.
const WALK: usize = 10_000;

/// Makes the hidden window of a detached node, owned by `owner`.
pub(crate) fn create(owner: Hwnd, handler: Handler) -> Option<Hwnd> {
    let class = w!("xui_d2d_pane");
    window::register_class_named(class, CS_DBLCLKS | CS_DROPSHADOW);
    let style = WS_POPUP | WS_CLIPCHILDREN;
    let hwnd = window::create_with(class, "", style, Some(owner), handler)?;
    let extended = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    // SAFETY: sets the extended style of the window just made, before it is
    // shown; the value is a style word, not a pointer.
    unsafe { SetWindowLongPtrW(hwnd.raw(), GWL_EXSTYLE, extended.0 as isize) };
    Some(hwnd)
}

/// Puts the window at `rect` (screen pixels) and shows or hides it, each only
/// when given. Neither activates it nor changes what it lies over.
pub(crate) fn place(hwnd: Hwnd, rect: Option<Rect>, show: Option<bool>) {
    let mut flags = SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER;
    if rect.is_none() {
        flags |= SWP_NOMOVE | SWP_NOSIZE;
    }
    match show {
        Some(true) => flags |= SWP_SHOWWINDOW,
        Some(false) => flags |= SWP_HIDEWINDOW,
        None => {}
    }
    let r = rect.unwrap_or_default();
    // SAFETY: a plain move of a window of this thread.
    let _ = unsafe {
        SetWindowPos(
            hwnd.raw(),
            None,
            r.left,
            r.top,
            r.width(),
            r.height(),
            flags,
        )
    };
}

/// Orders the windows as `order` has them, bottom first, where the highest of
/// them is now: they do not pass the windows of other applications.
pub(crate) fn stack(order: &[Hwnd]) {
    let Some((top, rest)) = order.split_last() else {
        return;
    };
    // SAFETY: a lookup that only reads and fails on a window that is gone.
    let above = |hwnd: HWND| unsafe { GetWindow(hwnd, GW_HWNDPREV) }.ok();
    let mut highest = top.raw();
    // Other processes reorder the list meanwhile, which could turn the walk in
    // circles, so it has an end.
    let walk = std::iter::successors(above(highest), |hwnd| above(*hwnd));
    for hwnd in walk.take(WALK) {
        if rest.iter().any(|other| other.raw() == hwnd) {
            highest = hwnd;
        }
    }
    let insert = |hwnd: Hwnd, after: HWND| {
        let flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER;
        // SAFETY: a plain reordering of a window of this thread.
        let _ = unsafe { SetWindowPos(hwnd.raw(), Some(after), 0, 0, 0, 0, flags) };
    };
    if highest != top.raw() {
        insert(*top, above(highest).unwrap_or(HWND_TOP));
    }
    for pair in order.windows(2).rev() {
        insert(pair[0], pair[1].raw());
    }
}

/// `rect` (screen pixels) where the user can reach it: as it is, or moved onto
/// the nearest monitor when its top edge is on none.
pub(crate) fn on_screen(rect: Rect) -> Rect {
    let inset = GRIP.0.min(rect.width() / 2 - 1).max(0);
    let grip = RECT {
        left: rect.left + inset,
        top: rect.top,
        right: rect.right - inset,
        bottom: rect.top + GRIP.1.min(rect.height()),
    };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: queries with valid pointers to initialised structs.
    let found = unsafe {
        if !MonitorFromRect(&grip, MONITOR_DEFAULTTONULL).is_invalid() {
            return rect;
        }
        GetMonitorInfoW(MonitorFromRect(&grip, MONITOR_DEFAULTTONEAREST), &mut info).as_bool()
    };
    if !found {
        return rect;
    }
    let work = info.rcWork;
    moved_into(
        rect,
        Rect::new(work.left, work.top, work.right, work.bottom),
    )
}

/// `rect` moved into `work` as little as possible; one too large keeps its
/// top left corner, by which it is dragged, in it.
fn moved_into(rect: Rect, work: Rect) -> Rect {
    let left = rect.left.min(work.right - rect.width()).max(work.left);
    let top = rect.top.min(work.bottom - rect.height()).max(work.top);
    Rect::new(left, top, left + rect.width(), top + rect.height())
}

/// Whether the window is shown, minimized or not.
pub(crate) fn is_visible(hwnd: Hwnd) -> bool {
    // SAFETY: a query on a window handle.
    unsafe { IsWindowVisible(hwnd.raw()).as_bool() }
}

/// The screen position of the window's client area.
pub(crate) fn client_origin(hwnd: Hwnd) -> (i32, i32) {
    let mut origin = POINT::default();
    // SAFETY: `origin` is a valid in/out pointer.
    let _ = unsafe { ClientToScreen(hwnd.raw(), &mut origin) };
    (origin.x, origin.y)
}

/// Whether the window is minimized, which puts its client area nowhere.
pub(crate) fn is_minimized(hwnd: Hwnd) -> bool {
    // SAFETY: a query on a window handle.
    unsafe { IsIconic(hwnd.raw()).as_bool() }
}

/// Whether the window takes input: one with a modal window over it does not.
pub(crate) fn is_enabled(hwnd: Hwnd) -> bool {
    // SAFETY: a query on a window handle.
    unsafe { IsWindowEnabled(hwnd.raw()).as_bool() }
}

/// Activates `owner`, for a press on one of its panes, unless it is active.
pub(crate) fn activate(owner: Hwnd) {
    // SAFETY: plain window calls; Windows may refuse the activation.
    unsafe {
        if GetForegroundWindow() != owner.raw() {
            let _ = SetForegroundWindow(owner.raw());
        }
    }
}

/// Whether the topmost window at a screen point is `hwnd` or a child of it.
pub(crate) fn is_at(hwnd: Hwnd, x: i32, y: i32) -> bool {
    // SAFETY: a lookup that only reads.
    unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) == hwnd.raw() }
}

/// Moves the child window `child` into `parent`.
pub(crate) fn adopt(child: Hwnd, parent: Hwnd) {
    // SAFETY: both are windows of this thread, and `child` is a `WS_CHILD`.
    let _ = unsafe { SetParent(child.raw(), Some(parent.raw())) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_off_the_monitor_moves_to_its_nearest_edges() {
        let work = Rect::new(-1000, 0, 0, 700);
        let at = |left, top| Rect::new(left, top, left + 200, top + 100);
        assert_eq!(moved_into(at(-3000, 300), work), at(-1000, 300));
        assert_eq!(moved_into(at(500, 900), work), at(-200, 600));
        let large = Rect::new(500, -90, 2500, 910);
        assert_eq!(moved_into(large, work), Rect::new(-1000, 0, 1000, 1000));
    }
}
