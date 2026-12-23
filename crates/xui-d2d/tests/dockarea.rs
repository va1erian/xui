#![cfg(windows)]
// Posting mouse messages to the window and reading the screen are Win32 calls;
// they are the one place this test needs `unsafe`, confined to `os`.

//! A `DockArea` in a real window: a drag that arrives as window messages floats
//! a panel and docks it again, and a floating panel is drawn, with what it
//! holds, above the content it covers.
//!
//! The mouse messages are posted to the window, so the pointer stays where it
//! is. The loop ends on the last step, and a watchdog fails the test instead of
//! letting it hang. Run inside the sandbox (`scripts\sandbox\run.ps1`).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Mutex;

use xui_core::Rect;
use xui_core::app::{App, Ui, app};
use xui_core::prelude::*;
use xui_d2d::D2dBackend;

mod os {
    #![allow(unsafe_code)]

    use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
    use windows::Win32::Graphics::Gdi::{ClientToScreen, GetDC, GetPixel, ReleaseDC};
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, PostMessageW, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    };
    use windows::core::{HSTRING, PCWSTR};

    fn window(title: &str) -> HWND {
        // SAFETY: a lookup by a string that outlives the call.
        unsafe { FindWindowW(PCWSTR::null(), &HSTRING::from(title)) }.expect("the window")
    }

    /// Drags with the left button from one client point to another.
    pub fn drag(title: &str, from: (i32, i32), to: (i32, i32)) {
        let hwnd = window(title);
        let middle = ((from.0 + to.0) / 2, (from.1 + to.1) / 2);
        for (message, (x, y)) in [
            (WM_LBUTTONDOWN, from),
            (WM_MOUSEMOVE, middle),
            (WM_MOUSEMOVE, to),
            (WM_LBUTTONUP, to),
        ] {
            let at = LPARAM(((y as isize) << 16) | (x as isize & 0xFFFF));
            // SAFETY: a post of a plain mouse message, which holds no pointer.
            let _ = unsafe { PostMessageW(Some(hwnd), message, WPARAM(0), at) };
        }
    }

    /// The on-screen colour at a client point.
    pub fn pixel(title: &str, (x, y): (i32, i32)) -> u32 {
        let hwnd = window(title);
        let mut at = POINT { x, y };
        // SAFETY: `at` is a valid out-pointer, and the screen's device context
        // is released after the one read.
        unsafe {
            let _ = ClientToScreen(hwnd, &mut at);
            let screen = GetDC(None);
            let colour = GetPixel(screen, at.x, at.y).0;
            ReleaseDC(None, screen);
            colour
        }
    }
}

/// The windows are on one screen, where one could cover the other, so the tests
/// take turns.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

const STEP_MS: u32 = 250;
const WATCHDOG_MS: u32 = 8000;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Step,
    Rearranged,
    TimedOut,
}

/// What the test looks at from outside the app.
#[derive(Default)]
struct Seen {
    dock: Handle<DockArea<Msg>>,
    button: Handle<Button<Msg>>,
    steps: Cell<u32>,
    changes: Cell<u32>,
    timed_out: Cell<bool>,
    /// The panel's caption and button: docked, then floating.
    colours: RefCell<Vec<[u32; 2]>>,
    /// Whether the panel floated after the first drag, and after the second.
    floated: RefCell<Vec<bool>>,
}

struct Window {
    title: &'static str,
    seen: Rc<Seen>,
}

impl Window {
    /// The button's bounds in the window; the caption is above it.
    fn button(&self, ui: &Ui<Msg>) -> Rect {
        ui.window_bounds(self.seen.button.get().id())
    }

    /// A point on the caption, left of the button's and clear of the title.
    fn caption(&self, ui: &Ui<Msg>) -> (i32, i32) {
        let button = self.button(ui);
        (button.left + button.width() * 3 / 4, button.top - 18)
    }

    fn look(&self, ui: &Ui<Msg>) {
        let button = self.button(ui);
        let fill = (button.left + 8, button.top + 6);
        self.seen.colours.borrow_mut().push([
            os::pixel(self.title, self.caption(ui)),
            os::pixel(self.title, fill),
        ]);
    }

    fn floats(&self) -> bool {
        self.seen.dock.get().state().panels[0].floating
    }
}

impl App for Window {
    type Msg = Msg;

    fn update(&mut self, msg: Msg, ui: &mut Ui<Msg>) {
        let seen = Rc::clone(&self.seen);
        match msg {
            Msg::Rearranged => seen.changes.set(seen.changes.get() + 1),
            Msg::TimedOut => {
                seen.timed_out.set(true);
                ui.quit();
            }
            Msg::Step => {
                seen.steps.set(seen.steps.get() + 1);
                let caption = self.caption(ui);
                match seen.steps.get() {
                    2 => {
                        self.look(ui);
                        os::drag(self.title, caption, (caption.0 + 250, caption.1 + 120));
                    }
                    4 => {
                        self.look(ui);
                        seen.floated.borrow_mut().push(self.floats());
                        os::drag(self.title, caption, (4, 200));
                    }
                    6 => {
                        seen.floated.borrow_mut().push(self.floats());
                        ui.quit();
                    }
                    _ => {}
                }
            }
        }
    }
}

/// Floats the panel with one drag and docks it again with another.
fn run(title: &'static str) -> Rc<Seen> {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let seen = Rc::new(Seen::default());
    let shared = Rc::clone(&seen);
    app(title)
        .size(640, 420)
        .backend(Rc::new(D2dBackend::new()))
        .run(move |ui| {
            let tools = button("Go").primary().bind(&shared.button);
            let area = dock_area(column().child(multiline_edit().fill(1)))
                .panel(dock_panel("tools", "T", column().padding(8).child(tools)).size(120, 160))
                .on_change(Msg::Rearranged)
                .bind(&shared.dock);
            ui.root(column().child(area.fill(1)))?;
            ui.every(STEP_MS, Msg::Step);
            ui.every(WATCHDOG_MS, Msg::TimedOut);
            Ok(Window {
                title,
                seen: shared,
            })
        })
        .unwrap();
    assert!(!seen.timed_out.get(), "the steps did not finish");
    seen
}

#[test]
fn a_drag_in_a_real_window_floats_a_panel_and_docks_it_again() {
    let seen = run("xui-d2d dock test");
    assert_eq!(*seen.floated.borrow(), [true, false]);
    assert_eq!(seen.changes.get(), 2);
}

#[test]
#[ignore = "reads the screen: needs an interactive desktop; run in the sandbox with --include-ignored"]
fn a_floating_panel_is_drawn_with_its_content_above_what_it_covers() {
    let seen = run("xui-d2d dock pixel test");
    let colours = seen.colours.borrow();
    let [docked, floating] = colours[..] else {
        panic!("two looks, not {}", colours.len());
    };
    assert_ne!(
        docked[0], docked[1],
        "the button stands out from the caption"
    );
    assert_eq!(floating, docked, "the caption and the button moved along");
}
