#![forbid(unsafe_code)]

//! Panes of a real window that is never shown, so the tests take no focus; run
//! them in the sandbox like every test that creates a window.

use std::cell::RefCell;

use windows::Win32::UI::WindowsAndMessaging::{WM_LBUTTONDOWN, WM_LBUTTONUP};
use xui_core::backend::{Backend, NodeKind, NodeSpec, ParentRef, PlatformSpec};
use xui_core::router::WidgetHost;

use super::super::D2dBackend;
use super::*;

/// A window with a detached node, its pane, and a press-sized node in that.
fn palette() -> (D2dBackend, WindowId, WidgetId) {
    let backend = D2dBackend::new();
    backend.init();
    let window = backend
        .open_window(&PlatformSpec::new("pane test"))
        .unwrap();
    let bounds = Rect::new(-60, 10, 40, 110);
    let spec = NodeSpec::new(NodeKind::Custom, bounds);
    let id = backend.create(ParentRef::Window(window), &spec).unwrap();
    assert!(backend.set_detached(id, true));
    (backend, window, id)
}

fn message(id: u32) -> Msg {
    Msg {
        id,
        wparam: 0,
        lparam: (10 << 16) | 10,
    }
}

#[test]
fn the_pointer_leaves_a_palette_that_a_modal_window_made_inert() {
    let (backend, window, id) = palette();
    let shared = &backend.shared;
    let hwnd = shared.panes.borrow()[&id].hwnd;
    let tracking = || shared.panes.borrow()[&id].tracking;
    let hover = || shared.windows.borrow()[&window.raw()].hover;
    let send = |message_id| shared.handle_pane(id, window, hwnd, message(message_id));
    // As the pointer moving over it leaves it, without asking Windows, which
    // would answer at once that the pointer is elsewhere.
    let enter = || {
        shared.set_tracking(window, Some(id), true);
        send(WM_MOUSEMOVE);
    };
    enter();
    assert_eq!((hover(), tracking()), (Some(id), true));

    backend.set_window_enabled(window, false);
    assert_eq!(send(WM_MOUSELEAVE), Some(0));
    assert_eq!((hover(), tracking()), (None, false));
    enter();
    assert_eq!(hover(), None, "inert under the modal window");

    backend.set_window_enabled(window, true);
    enter();
    assert_eq!(hover(), Some(id));
    backend.close_window(window);
}

#[test]
fn a_dialog_keeps_the_pointer_from_a_palette() {
    let (backend, window, id) = palette();
    let shared = &backend.shared;
    let hwnd = shared.panes.borrow()[&id].hwnd;
    let over = || {
        shared.set_tracking(window, Some(id), true);
        shared.handle_pane(id, window, hwnd, message(WM_MOUSEMOVE));
        shared.windows.borrow()[&window.raw()].hover
    };
    assert_eq!(over(), Some(id));
    let scrim = NodeSpec::new(NodeKind::Custom, backend.client_rect(window)).modal();
    let scrim = backend.create(ParentRef::Window(window), &scrim).unwrap();
    assert_eq!(over(), None);
    backend.raise(id);
    assert_eq!(over(), Some(id), "raised over the dialog");
    backend.raise(scrim);
    assert_eq!(over(), None);
    backend.destroy(scrim);
    assert_eq!(over(), Some(id));
    backend.close_window(window);
}

#[test]
fn a_press_and_the_wheel_in_a_palette_reach_its_node_in_its_coordinates() {
    #[derive(Default)]
    struct Log(RefCell<Vec<(WidgetId, &'static str, i32, i32)>>);
    impl WidgetHost for Log {
        fn deliver(&self, target: WidgetId, event: &Event) -> bool {
            let kind = match event {
                Event::MouseDown { .. } => "down",
                Event::MouseUp { .. } => "up",
                Event::MouseWheel { .. } => "wheel",
                _ => return true,
            };
            let (x, y) = event.position().unwrap();
            self.0.borrow_mut().push((target, kind, x, y));
            true
        }
    }

    let (backend, window, id) = palette();
    let log = Rc::new(Log::default());
    backend.set_event_sink(window, Rc::clone(&log) as Rc<dyn WidgetHost>);
    let shared = &backend.shared;
    let hwnd = shared.panes.borrow()[&id].hwnd;
    let send = |msg| shared.handle_pane(id, window, hwnd, msg);
    assert_eq!(send(message(WM_LBUTTONDOWN)), Some(0));
    assert_eq!(send(message(WM_LBUTTONUP)), Some(0));
    // The wheel comes with a place on the screen.
    let (left, top) = sys::client_origin(hwnd);
    let (x, y) = (left + 20, top + 30);
    let wheel = Msg {
        lparam: ((y as isize & 0xFFFF) << 16) | (x as isize & 0xFFFF),
        ..message(WM_MOUSEWHEEL)
    };
    assert_eq!(send(wheel), Some(0));
    assert_eq!(
        *log.0.borrow(),
        [
            (id, "down", 10, 10),
            (id, "up", 10, 10),
            (id, "wheel", 20, 30)
        ]
    );
    backend.close_window(window);
}

#[test]
fn windows_neither_closes_a_palette_nor_shows_it_with_its_owner() {
    let (backend, window, id) = palette();
    let shared = &backend.shared;
    let hwnd = shared.panes.borrow()[&id].hwnd;
    let send = |message_id| shared.handle_pane(id, window, hwnd, message(message_id));
    // The `lparam` says why: here, a change to the window that owns it.
    assert_eq!(send(WM_SHOWWINDOW), Some(0));
    assert_eq!(send(WM_CLOSE), Some(0));
    assert!(backend.is_detached(id));
    backend.close_window(window);
    assert!(shared.panes.borrow().is_empty());
}
