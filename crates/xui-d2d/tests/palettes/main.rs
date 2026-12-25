#![cfg(windows)]
// Posting mouse messages, moving the window and looking at the ones there are
// are Win32 calls; they are the one place this test needs `unsafe`, confined
// to `os`.

//! A detachable `DockArea` in a real window: a panel dragged out of it becomes
//! a desktop window that stays put when the main one moves, works, hides with
//! it, and docks when it is dragged back.
//!
//! The mouse messages are posted to the windows, so the pointer stays where it
//! is. The loop ends on the last step, and a watchdog fails the test instead of
//! letting it hang. Run inside the sandbox (`scripts\sandbox\run.ps1`).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Mutex;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use xui_core::Rect;
use xui_core::app::{App, Ui, app};
use xui_core::backend::{Backend, NodeKind, NodeSpec, ParentRef, PlatformSpec};
use xui_core::prelude::*;
use xui_d2d::D2dBackend;

mod dialogs;
mod os;

/// The windows are on one screen, where one could cover the other or go while
/// a test looks through them, so the tests take turns.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

const TITLE: &str = "xui-d2d palettes test";
const STEP_MS: u32 = 300;
const WATCHDOG_MS: u32 = 15_000;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Step,
    Go,
    Rearranged,
    TimedOut,
}

#[derive(Default)]
struct Seen {
    dock: Handle<DockArea<Msg>>,
    button: Handle<Button<Msg>>,
    step: Cell<u32>,
    clicks: Cell<u32>,
    timed_out: Cell<bool>,
    /// What went wrong, checked after the loop: a panic inside a window
    /// procedure would abort.
    wrong: RefCell<Vec<String>>,
    /// Where the palette was put, on the screen.
    put: Cell<os::Rect>,
    /// The main window's offset of the palette then.
    float: Cell<(f32, f32)>,
    finished: Cell<bool>,
}

struct Window {
    seen: Rc<Seen>,
}

impl Window {
    fn check(&self, what: &str, holds: bool) {
        if !holds {
            let step = self.seen.step.get();
            self.seen.wrong.borrow_mut().push(format!("{step}: {what}"));
        }
    }

    fn float(&self) -> (f32, f32) {
        let [x, y, ..] = self.seen.dock.get().state().panels[0].float;
        (x.value(), y.value())
    }

    /// The middle of the button, and a point on the caption above it, in the
    /// main window's coordinates.
    fn points(&self, ui: &Ui<Msg>) -> [(i32, i32); 2] {
        let button = ui.window_bounds(self.seen.button.get().id());
        let across = button.left + button.width() * 3 / 4;
        [
            (across, button.top + button.height() / 2),
            (across, button.top - 18),
        ]
    }

    fn step(&self, ui: &Ui<Msg>) {
        let seen = &self.seen;
        let dock = seen.dock.get();
        let main = os::main_window(TITLE);
        let [_, caption] = self.points(ui);
        let scale = ui.dpi() as f32 / 96.0;
        match seen.step.get() {
            1 => os::move_to(main, (60, 60)),
            2 => {
                self.check("starts docked", !dock.is_detached("tools"));
                self.check("no palette window yet", os::palette(main).is_none());
                let right = ui.client_rect().right;
                let out = (right + 160, caption.1 + 60);
                os::drag(main, caption, main, &[(right / 2, caption.1 + 20), out]);
            }
            4 => {
                self.check("dragged out, it is detached", dock.is_detached("tools"));
                let Some(palette) = os::palette(main) else {
                    return self.check("it has a window", false);
                };
                let (place, shown) = os::place(palette);
                let ours = os::place(main).0;
                self.check("it shows", shown);
                self.check("it lies outside the main window", place.0 >= ours.2);
                let [button, _] = self.points(ui);
                let on_screen = os::to_screen(main, button);
                let inside = on_screen.0 > place.0 && on_screen.0 < place.2;
                self.check("its content is in it", inside);
                seen.put.set(place);
                seen.float.set(self.float());
                let local = (on_screen.0 - place.0, on_screen.1 - place.1);
                os::click(palette, local);
            }
            6 => {
                self.check("its button works", seen.clicks.get() == 1);
                let palette = os::palette(main).expect("the palette");
                self.check("it is never active", os::stays_inactive(palette));
                let main_at = os::place(main).0;
                os::move_to(main, (main_at.0 + 40, main_at.1 + 30));
            }
            7 => {
                let palette = os::palette(main).expect("the palette");
                self.check(
                    "it stays when the main window moves",
                    os::place(palette).0 == seen.put.get(),
                );
                let (before, now) = (seen.float.get(), self.float());
                let by = ((before.0 - now.0) * scale, (before.1 - now.1) * scale);
                self.check(
                    "the state follows",
                    by.0.round() == 40.0 && by.1.round() == 30.0,
                );
                os::minimize(main, true);
            }
            8 => {
                let palette = os::palette(main).expect("the palette");
                self.check("it hides with the main window", !os::place(palette).1);
                os::minimize(main, false);
            }
            10 => {
                let palette = os::palette(main).expect("the palette");
                self.check(
                    "it comes back where it was",
                    os::place(palette) == (seen.put.get(), true),
                );
                let (at, put) = (os::to_screen(main, caption), seen.put.get());
                let local = (at.0 - put.0, at.1 - put.1);
                os::drag(palette, local, main, &[(300, 200), (4, 200)]);
            }
            12 => {
                self.check("dragged back, it docks", !dock.is_detached("tools"));
                self.check("its window is gone", os::palette(main).is_none());
                self.check("it is docked", !dock.state().panels[0].floating);
                seen.finished.set(true);
                ui.quit();
            }
            _ => {}
        }
    }
}

impl App for Window {
    type Msg = Msg;

    fn update(&mut self, msg: Msg, ui: &mut Ui<Msg>) {
        let seen = Rc::clone(&self.seen);
        match msg {
            Msg::Rearranged => {}
            Msg::Go => seen.clicks.set(seen.clicks.get() + 1),
            Msg::TimedOut => {
                seen.timed_out.set(true);
                ui.quit();
            }
            Msg::Step => {
                seen.step.set(seen.step.get() + 1);
                self.step(ui);
            }
        }
    }
}

#[test]
#[ignore = "needs an interactive desktop to activate its window on; run in the sandbox with --include-ignored"]
fn a_panel_dragged_out_is_a_desktop_window_until_it_is_dragged_back() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let seen = Rc::new(Seen::default());
    let shared = Rc::clone(&seen);
    app(TITLE)
        .size(480, 360)
        .backend(Rc::new(D2dBackend::new()))
        .run(move |ui| {
            let go = button("Go").primary().on_click(Msg::Go);
            let tools = column().padding(8).child(go.bind(&shared.button));
            let area = dock_area(column().child(multiline_edit().fill(1)))
                .panel(dock_panel("tools", "T", tools).size(120, 160))
                .detachable()
                .on_change(Msg::Rearranged)
                .bind(&shared.dock);
            ui.root(column().child(area.fill(1)))?;
            ui.every(STEP_MS, Msg::Step);
            ui.every(WATCHDOG_MS, Msg::TimedOut);
            Ok(Window { seen: shared })
        })
        .unwrap();
    assert!(!seen.timed_out.get(), "the steps did not finish");
    assert_eq!(*seen.wrong.borrow(), Vec::<String>::new());
    assert!(seen.finished.get());
}

/// A native surface goes along with the node it is in, and the window of a
/// destroyed node goes too. The main window is never shown.
#[test]
fn a_native_surface_moves_between_the_window_and_the_palette() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let backend = D2dBackend::new();
    backend.init();
    let title = "xui-d2d palette surface test";
    let window = backend.open_window(&PlatformSpec::new(title)).unwrap();
    let main = os::main_window(title);
    let node = |parent, bounds| {
        let spec = NodeSpec::new(NodeKind::Container, bounds);
        backend.create(parent, &spec).unwrap()
    };
    let place = Rect::new(-40, 10, 160, 110);
    let palette = node(ParentRef::Window(window), place);
    let view = node(ParentRef::Widget(palette), Rect::new(10, 10, 90, 90));
    backend.set_native_surface(view, true);
    assert!(os::holds_surface(main));

    assert!(backend.set_detached(palette, true));
    assert!(backend.is_detached(palette) && !backend.is_detached(view));
    let pane = os::palette(main).expect("a window for the node");
    assert!(os::holds_surface(pane) && !os::holds_surface(main));
    // A window not shown yet is still being put in place, palettes included.
    os::move_to(main, (90, 70));
    assert_eq!(backend.bounds(palette), place);
    assert_eq!(os::place(pane).0.0, os::to_screen(main, (-40, 10)).0);

    assert!(backend.set_detached(palette, false));
    assert!(os::holds_surface(main) && os::palette(main).is_none());
    assert!(backend.native_surface(view).is_some());

    assert!(backend.set_detached(palette, true));
    let held = backend.native_surface(view).unwrap();
    let RawWindowHandle::Win32(raw) = held.window_handle().unwrap().as_raw() else {
        panic!("a Win32 window");
    };
    let raw = raw.hwnd.get();
    assert!(os::is_child(raw, os::palette(main).unwrap()));
    backend.destroy(palette);
    assert!(os::palette(main).is_none());
    assert!(os::is_child(raw, main), "its holder still draws on it");
    backend.close_window(window);
}

/// Palettes lie over one another as their nodes are painted. The windows are
/// never shown.
#[test]
fn a_raised_palette_goes_over_the_others() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let backend = D2dBackend::new();
    backend.init();
    let title = "xui-d2d palette order test";
    let window = backend.open_window(&PlatformSpec::new(title)).unwrap();
    let main = os::main_window(title);
    // Told apart by their widths.
    let nodes = [100, 110, 120].map(|width| {
        let spec = NodeSpec::new(NodeKind::Container, Rect::new(0, 0, width, 80));
        let id = backend.create(ParentRef::Window(window), &spec).unwrap();
        assert!(backend.set_detached(id, true));
        id
    });
    let widths = || {
        let places = os::palettes(main).into_iter().map(|hwnd| os::place(hwnd).0);
        places.map(|at| at.2 - at.0).collect::<Vec<_>>()
    };
    assert_eq!(widths(), [120, 110, 100], "topmost first");
    backend.raise(nodes[0]);
    assert_eq!(widths(), [100, 120, 110]);
    backend.raise(nodes[1]);
    assert_eq!(widths(), [110, 100, 120]);
    backend.close_window(window);
    assert!(os::palettes(main).is_empty());
}

/// The palette's own look, against the same panel docked.
#[test]
#[ignore = "reads the screen: needs an interactive desktop; run in the sandbox with --include-ignored"]
fn a_palette_is_drawn_outside_the_window_as_it_is_inside() {
    const TITLE: &str = "xui-d2d palettes pixel test";

    #[derive(Default)]
    struct Look {
        dock: Handle<DockArea<Msg>>,
        button: Handle<Button<Msg>>,
        step: Cell<u32>,
        colours: RefCell<Vec<[u32; 2]>>,
    }
    struct Watch(Rc<Look>);
    impl App for Watch {
        type Msg = Msg;
        fn update(&mut self, msg: Msg, ui: &mut Ui<Msg>) {
            let look = &self.0;
            if msg == Msg::TimedOut {
                ui.quit();
            }
            if msg != Msg::Step {
                return;
            }
            look.step.set(look.step.get() + 1);
            let main = os::main_window(TITLE);
            let see = || {
                let button = ui.window_bounds(look.button.get().id());
                let fill = (button.left + 8, button.top + 6);
                let caption = (button.left + button.width() * 3 / 4, button.top - 18);
                let colours = [fill, caption].map(|at| os::pixel(os::to_screen(main, at)));
                look.colours.borrow_mut().push(colours);
            };
            match look.step.get() {
                1 => os::move_to(main, (200, 60)),
                3 => {
                    see();
                    let place = [-150.0, 40.0, 120.0, 160.0].map(Dip);
                    look.dock.get().float("tools", place);
                }
                5 => {
                    see();
                    ui.quit();
                }
                _ => {}
            }
        }
    }

    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let look = Rc::new(Look::default());
    let shared = Rc::clone(&look);
    app(TITLE)
        .size(480, 360)
        .backend(Rc::new(D2dBackend::new()))
        .run(move |ui| {
            let tools = column()
                .padding(8)
                .child(button("Go").primary().bind(&shared.button));
            let area = dock_area(column())
                .panel(dock_panel("tools", "T", tools).size(120, 160))
                .detachable()
                .bind(&shared.dock);
            ui.root(column().child(area.fill(1)))?;
            ui.every(STEP_MS, Msg::Step);
            ui.every(WATCHDOG_MS, Msg::TimedOut);
            Ok(Watch(shared))
        })
        .unwrap();
    let colours = look.colours.borrow();
    let [docked, detached] = colours[..] else {
        panic!("two looks, not {}", colours.len());
    };
    assert_ne!(docked[0], docked[1], "the button stands out");
    // The button's gradient is not quite the same at another width.
    let near = |a: u32, b: u32| {
        let channels = a.to_le_bytes().into_iter().zip(b.to_le_bytes());
        channels.into_iter().all(|(a, b)| a.abs_diff(b) <= 3)
    };
    let same = near(detached[0], docked[0]) && near(detached[1], docked[1]);
    assert!(same, "{detached:x?} is not {docked:x?}");
}
