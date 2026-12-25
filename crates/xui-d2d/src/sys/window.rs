//! Top-level windows: the window class, the message trampoline and the
//! operations the backend needs on a window.

use std::cell::Cell;
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT, ScreenToClient, UpdateWindow,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow,
    SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetKeyState, ReleaseCapture, SetCapture, SetFocus, TME_LEAVE, TRACKMOUSEEVENT,
    TrackMouseEvent, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CS_DBLCLKS, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow,
    GWLP_USERDATA, GetClientRect, GetWindowLongPtrW, HMENU, IDC_ARROW, IDC_HAND, IDC_IBEAM,
    IDC_SIZENESW, IDC_SIZENS, IDC_SIZENWSE, IDC_SIZEWE, IDC_WAIT, IsZoomed, KillTimer, LoadCursorW,
    PostMessageW, RegisterClassExW, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOW, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOZORDER, SetCursor, SetTimer, SetWindowLongPtrW, SetWindowPos, SetWindowTextW,
    ShowWindow, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_DPICHANGED, WM_NCCREATE, WM_NCDESTROY,
    WNDCLASS_STYLES, WNDCLASSEXW, WS_CLIPCHILDREN, WS_MAXIMIZEBOX, WS_MINIMIZEBOX,
    WS_OVERLAPPEDWINDOW, WS_THICKFRAME,
};
use windows::core::{HSTRING, PCWSTR, w};
use xui_core::backend::Cursor;
use xui_core::message::Modifiers;
use xui_core::{Dip, Rect};

/// A native window handle; opaque outside the `sys` module.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Hwnd(isize);

impl Hwnd {
    pub(super) fn raw(self) -> HWND {
        HWND(self.0 as *mut _)
    }

    /// The handle as the integer Win32 passes around.
    pub(crate) fn value(self) -> isize {
        self.0
    }
}

/// One window message, as the window procedure received it.
#[derive(Clone, Copy)]
pub(crate) struct Msg {
    pub(crate) id: u32,
    pub(crate) wparam: usize,
    pub(crate) lparam: isize,
}

/// A window's message handler: `Some(result)` when it handled the message,
/// `None` to leave it to the default window procedure.
pub(crate) type Handler = Rc<dyn Fn(Hwnd, Msg) -> Option<isize>>;

/// The message `post_wake` posts, handled as `Event::Wake`.
pub(crate) const WM_WAKE: u32 = WM_APP + 1;

pub(super) const CLASS: PCWSTR = w!("xui_d2d_window");

/// Makes the process per-monitor DPI aware (v2). Idempotent; a second call
/// fails harmlessly.
pub(crate) fn init() {
    // SAFETY: a plain call with a documented constant; it only changes the
    // process's DPI awareness and is allowed to fail once it is set.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

/// What the window procedure owns for one window: the handler, and whether the
/// procedure has adopted this slot yet (on `WM_NCCREATE`).
///
/// `create` keeps its own `Rc` to the slot, so on a failed creation it can tell
/// whether the procedure took the slot's other reference (and will release it
/// on `WM_NCDESTROY`) or never saw the window.
struct Slot {
    handler: Handler,
    adopted: Cell<bool>,
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_NCCREATE {
        // SAFETY: for WM_NCCREATE, `lparam` points to the CREATESTRUCTW whose
        // `lpCreateParams` is the `Rc<Slot>` raw pointer `create` passed.
        let params = unsafe { (*(lparam.0 as *const CREATESTRUCTW)).lpCreateParams };
        // A window made without a slot (the clipboard's message window) has no
        // handler: its messages take the default procedure.
        if !params.is_null() {
            // SAFETY: `params` is a live `Slot` (see above); marking it adopted
            // before storing it means `create` sees the procedure owns a
            // reference.
            unsafe { (*(params as *const Slot)).adopted.set(true) };
            // SAFETY: `hwnd` is the window being created.
            unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, params as isize) };
        }
    }
    // SAFETY: the user data is either 0 or the `Rc<Slot>` raw pointer stored
    // above, whose reference this procedure releases on WM_NCDESTROY below.
    let slot = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const Slot;
    if slot.is_null() {
        // SAFETY: forwarding the message this procedure received.
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    // SAFETY: `slot` is live (see above); the clone keeps the handler alive
    // across a re-entrant destroy of this window.
    let handler = unsafe { Rc::clone(&(*slot).handler) };
    let result = handler(
        Hwnd(hwnd.0 as isize),
        Msg {
            id: msg,
            wparam: wparam.0,
            lparam: lparam.0,
        },
    );
    if msg == WM_NCDESTROY {
        // SAFETY: the last message for this window; nothing reads the slot
        // once the user data is cleared, and this releases the one reference
        // the procedure took from `create`.
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Rc::from_raw(slot));
        }
    }
    match result {
        Some(value) => LRESULT(value),
        // SAFETY: forwarding the message this procedure received.
        None => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

pub(super) fn register_class() {
    register_class_named(CLASS, CS_DBLCLKS);
}

/// Registers a class served by [`wndproc`], with the arrow cursor and the
/// executable's default icon (none when it has no icon resource).
pub(super) fn register_class_named(name: PCWSTR, style: WNDCLASS_STYLES) {
    let icon = super::icon::class_icon();
    // SAFETY: registers a class whose procedure is `wndproc`; registering the
    // same class twice fails harmlessly, which is what makes this idempotent.
    unsafe {
        let Ok(instance) = GetModuleHandleW(None) else {
            return;
        };
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hIcon: icon,
            lpszClassName: name,
            ..Default::default()
        };
        RegisterClassExW(&class);
    }
}

/// Creates a hidden top-level window whose client area is `width` x `height`
/// design units at the DPI of the monitor it lands on. An `owner` keeps it
/// above itself, without a task bar button of its own.
pub(crate) fn create(
    title: &str,
    width: Dip,
    height: Dip,
    resizable: bool,
    owner: Option<Hwnd>,
    handler: Handler,
) -> Option<Hwnd> {
    register_class();
    // `WS_CLIPCHILDREN` keeps the parent's painting off a native surface.
    let mut style = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
    if !resizable {
        style &= !(WS_THICKFRAME | WS_MAXIMIZEBOX);
    }
    // An owned window has no task bar button to restore it from.
    if owner.is_some() {
        style &= !WS_MINIMIZEBOX;
    }
    let hwnd = create_with(CLASS, title, style, owner, handler)?;
    let dpi = dpi(hwnd);
    let mut frame = RECT {
        left: 0,
        top: 0,
        right: width.to_px(dpi).value(),
        bottom: height.to_px(dpi).value(),
    };
    // SAFETY: `frame` is a valid RECT and `hwnd` was just created.
    unsafe {
        let _ = AdjustWindowRectExForDpi(&mut frame, style, false, WINDOW_EX_STYLE(0), dpi);
        let _ = SetWindowPos(
            hwnd.raw(),
            None,
            0,
            0,
            frame.right - frame.left,
            frame.bottom - frame.top,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
    Some(hwnd)
}

/// Creates a window of `class` whose messages go to `handler`. `parent`, when
/// given, is the parent of a `WS_CHILD` window and the owner of any other.
pub(super) fn create_with(
    class: PCWSTR,
    title: &str,
    style: WINDOW_STYLE,
    parent: Option<Hwnd>,
    handler: Handler,
) -> Option<Hwnd> {
    // SAFETY: a plain module-handle query.
    let instance = unsafe { GetModuleHandleW(None) }.ok()?;
    let slot = Rc::new(Slot {
        handler,
        adopted: Cell::new(false),
    });
    // The procedure's reference: released by it on WM_NCDESTROY, or below if
    // it never saw the window.
    let params = Rc::into_raw(Rc::clone(&slot));
    // SAFETY: creates a window of a class registered with `wndproc`. `params`
    // is the `Rc<Slot>` reference `wndproc` adopts on WM_NCCREATE and releases
    // on WM_NCDESTROY; `parent` is a live window of this thread.
    let created = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            &HSTRING::from(title),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            parent.map(Hwnd::raw),
            Some(HMENU::default()),
            Some(instance.into()),
            Some(params as *const _),
        )
    };
    let Ok(hwnd) = created else {
        if !slot.adopted.get() {
            // SAFETY: the procedure never adopted the slot, so the reference
            // `params` carries is still ours to release. When it did adopt
            // it, the system has sent (or will send) WM_NCDESTROY for the
            // half-built window and the procedure releases it there.
            unsafe { drop(Rc::from_raw(params)) };
        }
        return None;
    };
    Some(Hwnd(hwnd.0 as isize))
}

/// The window's DPI.
pub(crate) fn dpi(hwnd: Hwnd) -> u32 {
    // SAFETY: a query on a window handle; an invalid handle returns 0.
    match unsafe { GetDpiForWindow(hwnd.raw()) } {
        0 => 96,
        dpi => dpi,
    }
}

/// The client area's size in device pixels.
pub(crate) fn client_size(hwnd: Hwnd) -> (i32, i32) {
    let mut rect = RECT::default();
    // SAFETY: `rect` is a valid out-pointer.
    let _ = unsafe { GetClientRect(hwnd.raw(), &mut rect) };
    (rect.right - rect.left, rect.bottom - rect.top)
}

/// Destroys the window; its handler receives `WM_NCDESTROY` and is dropped.
pub(crate) fn destroy(hwnd: Hwnd) {
    // SAFETY: destroying a window this thread created.
    let _ = unsafe { DestroyWindow(hwnd.raw()) };
}

/// Shows the window and paints it once.
pub(crate) fn show(hwnd: Hwnd) {
    // SAFETY: plain window calls on a handle this crate created.
    unsafe {
        let _ = ShowWindow(hwnd.raw(), SW_SHOW);
        let _ = UpdateWindow(hwnd.raw());
    }
}

/// Retitles the window.
pub(crate) fn set_title(hwnd: Hwnd, title: &str) {
    // SAFETY: the HSTRING outlives the call.
    let _ = unsafe { SetWindowTextW(hwnd.raw(), &HSTRING::from(title)) };
}

/// Marks `rect` (client pixels) as needing a repaint, or the whole client
/// area when `None`.
pub(crate) fn invalidate(hwnd: Hwnd, rect: Option<Rect>) {
    let native = rect.map(|r| RECT {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    });
    // SAFETY: the optional rect pointer is valid for the call.
    let _ = unsafe {
        InvalidateRect(
            Some(hwnd.raw()),
            native.as_ref().map(|r| r as *const _),
            false,
        )
    };
}

/// Starts a repeating timer; `id` must be non-zero.
pub(crate) fn set_timer(hwnd: Hwnd, id: usize, millis: u32) -> bool {
    // SAFETY: a timer on a window of this thread, with no callback.
    unsafe { SetTimer(Some(hwnd.raw()), id, millis.max(1), None) != 0 }
}

/// Stops a timer started with [`set_timer`].
pub(crate) fn kill_timer(hwnd: Hwnd, id: usize) {
    // SAFETY: killing an unknown timer fails harmlessly.
    let _ = unsafe { KillTimer(Some(hwnd.raw()), id) };
}

/// Posts [`WM_WAKE`] to the window; safe from any thread.
pub(crate) fn post_wake(hwnd: Hwnd) {
    // SAFETY: `PostMessageW` is documented thread-safe; a dead handle fails.
    let _ = unsafe { PostMessageW(Some(hwnd.raw()), WM_WAKE, WPARAM(0), LPARAM(0)) };
}

/// Asks to be told when the pointer leaves the client area.
pub(crate) fn track_leave(hwnd: Hwnd) {
    let mut track = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: hwnd.raw(),
        dwHoverTime: 0,
    };
    // SAFETY: `track` is a fully initialised struct.
    let _ = unsafe { TrackMouseEvent(&mut track) };
}

/// Captures the mouse for the window, so moves and releases arrive outside it.
pub(crate) fn capture(hwnd: Hwnd) {
    // SAFETY: capture for a window of this thread.
    unsafe { SetCapture(hwnd.raw()) };
}

/// Releases a mouse capture.
pub(crate) fn release_capture() {
    // SAFETY: releasing capture is always allowed.
    let _ = unsafe { ReleaseCapture() };
}

/// Gives the window the keyboard focus.
pub(crate) fn focus(hwnd: Hwnd) {
    // SAFETY: focus for a window of this thread.
    let _ = unsafe { SetFocus(Some(hwnd.raw())) };
}

/// Enables or disables the whole window.
pub(crate) fn set_enabled(hwnd: Hwnd, enabled: bool) {
    // SAFETY: plain window call.
    let _ = unsafe { EnableWindow(hwnd.raw(), enabled) };
}

/// Minimizes the window.
pub(crate) fn minimize(hwnd: Hwnd) {
    // SAFETY: plain window call.
    let _ = unsafe { ShowWindow(hwnd.raw(), SW_MINIMIZE) };
}

/// Maximizes the window, or restores it when it is maximized.
pub(crate) fn toggle_maximize(hwnd: Hwnd) {
    let command = if is_maximized(hwnd) {
        SW_RESTORE
    } else {
        SW_MAXIMIZE
    };
    // SAFETY: plain window call.
    let _ = unsafe { ShowWindow(hwnd.raw(), command) };
}

/// Whether the window is maximized.
pub(crate) fn is_maximized(hwnd: Hwnd) -> bool {
    // SAFETY: a query on a window handle.
    unsafe { IsZoomed(hwnd.raw()).as_bool() }
}

/// Matches the title bar to the theme (Windows 10 1809+; ignored elsewhere).
pub(crate) fn set_dark_title_bar(hwnd: Hwnd, dark: bool) {
    let value = i32::from(dark);
    // SAFETY: the attribute value is a 4-byte BOOL that outlives the call.
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd.raw(),
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &value as *const i32 as *const _,
            size_of::<i32>() as u32,
        )
    };
}

/// Shows the system cursor that matches `cursor`.
pub(crate) fn set_cursor(cursor: Cursor) {
    let id = match cursor {
        Cursor::Default => IDC_ARROW,
        Cursor::Hand => IDC_HAND,
        Cursor::Text => IDC_IBEAM,
        Cursor::SizeHorizontal => IDC_SIZEWE,
        Cursor::SizeVertical => IDC_SIZENS,
        Cursor::SizeNwSe => IDC_SIZENWSE,
        Cursor::SizeNeSw => IDC_SIZENESW,
        Cursor::Busy => IDC_WAIT,
    };
    // SAFETY: loading a shared system cursor and selecting it.
    unsafe {
        if let Ok(handle) = LoadCursorW(None, id) {
            SetCursor(Some(handle));
        }
    }
}

/// Converts a point from screen to client coordinates.
pub(crate) fn screen_to_client(hwnd: Hwnd, x: i32, y: i32) -> (i32, i32) {
    let mut point = POINT { x, y };
    // SAFETY: `point` is a valid in/out pointer.
    let _ = unsafe { ScreenToClient(hwnd.raw(), &mut point) };
    (point.x, point.y)
}

/// The Ctrl, Shift, Alt and Windows keys held now.
pub(crate) fn modifiers() -> Modifiers {
    let down = |key: i32| {
        // SAFETY: a keyboard state query.
        let state = unsafe { GetKeyState(key) };
        state < 0
    };
    Modifiers {
        ctrl: down(i32::from(VK_CONTROL.0)),
        shift: down(i32::from(VK_SHIFT.0)),
        alt: down(i32::from(VK_MENU.0)),
        win: down(i32::from(VK_LWIN.0)) || down(i32::from(VK_RWIN.0)),
    }
}

/// Runs `draw` with the rectangle that needs repainting, inside a
/// `BeginPaint`/`EndPaint` pair that also marks the window valid.
pub(crate) fn paint(hwnd: Hwnd, draw: impl FnOnce(Rect)) {
    let mut ps = PAINTSTRUCT::default();
    // SAFETY: `ps` is a valid out-struct; `EndPaint` below closes this call.
    unsafe { BeginPaint(hwnd.raw(), &mut ps) };
    let dirty = Rect::new(
        ps.rcPaint.left,
        ps.rcPaint.top,
        ps.rcPaint.right,
        ps.rcPaint.bottom,
    );
    draw(dirty);
    // SAFETY: closes the `BeginPaint` above with the same struct.
    let _ = unsafe { EndPaint(hwnd.raw(), &ps) };
}

/// Moves the window to the rectangle Windows suggests in a `WM_DPICHANGED`
/// message, and returns it. `None` for any other message.
pub(crate) fn apply_suggested_rect(hwnd: Hwnd, msg: Msg) -> Option<Rect> {
    if msg.id != WM_DPICHANGED {
        return None;
    }
    // SAFETY: for WM_DPICHANGED, `lparam` points to a RECT valid for the
    // duration of the message.
    let suggested = unsafe { *(msg.lparam as *const RECT) };
    // SAFETY: a plain window move on a window of this thread.
    let _ = unsafe {
        SetWindowPos(
            hwnd.raw(),
            None,
            suggested.left,
            suggested.top,
            suggested.right - suggested.left,
            suggested.bottom - suggested.top,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };
    Some(Rect::new(
        suggested.left,
        suggested.top,
        suggested.right,
        suggested.bottom,
    ))
}

pub(crate) use super::pump::{Frames, post_quit, run_loop, run_nested};
pub(crate) use super::refresh::refresh_hz;
