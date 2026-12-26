//! A real `winit` window tells its nodes when the pointer or the activation
//! leaves it: window messages posted to it come out as `MouseLeave` and
//! `Activate`. The rules behind them are unit tests of the handler; this is
//! the way from `winit` to it.
//!
//! `winit` needs the main thread, so this target uses `harness = false` and
//! runs from `main`. It opens a window: on a shared desktop run it through
//! `scripts/sandbox/run.ps1`. It posts Win32 messages, so elsewhere it skips.
//! A watchdog ends the process if the loop stalls.

#[cfg(not(windows))]
fn main() {
    eprintln!("skip: the test posts Win32 messages");
}

// Returned rather than passed to `process::exit`, which on Windows ends the
// process before its coverage profile is written.
#[cfg(windows)]
fn main() -> std::process::ExitCode {
    windowed::run().into()
}

#[cfg(windows)]
mod windowed {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use std::time::Duration;

    use xui_canvas::WinitBackend;
    use xui_core::backend::{
        Backend, Event, NodeKind, NodeSpec, ParentRef, PlatformSpec, WidgetId, WindowId,
    };
    use xui_core::router::WidgetHost;
    use xui_core::{Dip, Rect};

    use super::native::{self, Post};

    const TITLE: &str = "xui-canvas winit presence test";
    /// Time for the posted messages to come back as events.
    const STEP_MS: u32 = 200;

    /// Runs one step of the script on every timer tick and records the events.
    struct Script {
        backend: Rc<WinitBackend>,
        window: WindowId,
        node: Cell<WidgetId>,
        step: Cell<u32>,
        events: RefCell<Vec<(WidgetId, Event)>>,
        failure: RefCell<Option<String>>,
    }

    impl Script {
        fn check(&self, what: &str, seen: impl Fn(&[(WidgetId, Event)]) -> bool) {
            let events = self.events.take();
            if !seen(&events) {
                let text = format!("{what}; events: {events:?}");
                self.failure.borrow_mut().get_or_insert(text);
            }
        }

        fn tick(&self) {
            let node = self.node.get();
            let step = self.step.replace(self.step.get() + 1);
            match step {
                0 => {
                    self.events.take();
                    native::post(TITLE, &[Post::Move(20, 20), Post::Leave]);
                }
                1 => {
                    self.check("the pointer moved over the node, then left", |events| {
                        let moved = events.iter().position(|(id, event)| {
                            *id == node && matches!(event, Event::MouseMove { .. })
                        });
                        let left = events
                            .iter()
                            .rposition(|event| *event == (node, Event::MouseLeave));
                        moved.is_some() && moved < left
                    });
                    self.backend.focus(node);
                    native::post(TITLE, &[Post::Activate, Post::Deactivate]);
                }
                _ => {
                    self.check(
                        "the window, then its focused node, was deactivated",
                        |events| {
                            let lost: Vec<WidgetId> = events
                                .iter()
                                .filter(|(_, event)| {
                                    matches!(event, Event::Activate { active: false, .. })
                                })
                                .map(|(id, _)| *id)
                                .collect();
                            lost.starts_with(&[WidgetId::NONE, node])
                        },
                    );
                    self.backend.quit(0);
                }
            }
        }
    }

    impl WidgetHost for Script {
        fn deliver(&self, target: WidgetId, event: &Event) -> bool {
            if matches!(event, Event::Timer { .. }) {
                self.tick();
            } else {
                self.events.borrow_mut().push((target, *event));
            }
            true
        }
    }

    /// `0` passes, `1` fails.
    pub fn run() -> u8 {
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(20));
            eprintln!("fail: the event loop did not quit within 20 s");
            std::process::exit(1);
        });
        let backend = Rc::new(WinitBackend::new());
        let spec = PlatformSpec::new(TITLE).size(Dip(200.0), Dip(120.0));
        let window = backend.open_window(&spec).expect("a window");
        let script = Rc::new(Script {
            backend: Rc::clone(&backend),
            window,
            node: Cell::new(WidgetId::NONE),
            step: Cell::new(0),
            events: RefCell::default(),
            failure: RefCell::default(),
        });
        backend.set_event_sink(window, Rc::clone(&script) as Rc<dyn WidgetHost>);
        backend.run_with(window, &mut || {
            let spec = NodeSpec::new(NodeKind::Custom, Rect::new(0, 0, 100, 100));
            let node = script
                .backend
                .create(ParentRef::Window(script.window), &spec);
            script.node.set(node.expect("a node"));
            script.backend.set_timer(script.window, STEP_MS);
        });
        if script.step.get() < 3 {
            eprintln!("fail: the loop ended at step {}", script.step.get());
            return 1;
        }
        if let Some(failure) = script.failure.take() {
            eprintln!("fail: {failure}");
            return 1;
        }
        println!("ok: the nodes heard the pointer and the activation leave");
        0
    }
}

/// The Win32 calls that stand in for the user.
#[cfg(windows)]
#[allow(unsafe_code)]
mod native {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, PostMessageW, WM_KILLFOCUS, WM_MOUSEMOVE, WM_NCACTIVATE, WM_SETFOCUS,
    };
    use windows::core::HSTRING;

    /// `WM_MOUSELEAVE` (0x02A3 in winuser.h), which the `windows` crate keeps
    /// among the common controls.
    const WM_MOUSELEAVE: u32 = 0x02A3;

    /// What the user does to the window.
    pub enum Post {
        Move(i16, i16),
        Leave,
        Activate,
        Deactivate,
    }

    /// Posts `posts` to this process's window called `title`.
    pub fn post(title: &str, posts: &[Post]) {
        // SAFETY: the string outlives the call, which only reads it.
        let hwnd = unsafe { FindWindowW(None, &HSTRING::from(title)) }.expect("the window");
        let send = |id: u32, wparam: usize, lparam: isize| {
            // SAFETY: posting takes no pointers for these messages, and a
            // window that is gone makes it fail.
            unsafe { PostMessageW(Some(hwnd), id, WPARAM(wparam), LPARAM(lparam)) }
                .expect("post a message");
        };
        for post in posts {
            match *post {
                Post::Move(x, y) => {
                    send(WM_MOUSEMOVE, 0, (isize::from(y) << 16) | isize::from(x));
                }
                Post::Leave => send(WM_MOUSELEAVE, 0, 0),
                // `winit` calls a window focused when it is active and has the
                // keyboard focus.
                Post::Activate => {
                    send(WM_NCACTIVATE, 1, 0);
                    send(WM_SETFOCUS, 0, 0);
                }
                Post::Deactivate => send(WM_KILLFOCUS, 0, 0),
            }
        }
    }
}
