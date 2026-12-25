#![forbid(unsafe_code)]

//! Palettes and what covers or hides the main window: an open dialog, and
//! minimizing it.

use xui_core::widget::Dialog;

use super::*;

const TITLE: &str = "xui-d2d palettes dialog test";

struct Watch {
    seen: Rc<Seen>,
    dialog: Dialog<Msg>,
}

impl Watch {
    /// Whether the palette over the window and the one beside it show.
    fn check(&self, what: &str, expected: (bool, bool)) {
        let main = os::main_window(TITLE);
        let mut shown = os::palettes(main).into_iter().map(os::place);
        let right = os::place(main).0.2;
        let (over, beside): (Vec<_>, Vec<_>) = shown.by_ref().partition(|(at, _)| at.0 < right);
        let shows = |palettes: &[(os::Rect, bool)]| palettes.iter().any(|(_, shown)| *shown);
        let found = (shows(&over), shows(&beside));
        if found != expected {
            let wrong = format!("{what}: {found:?}, not {expected:?}");
            self.seen.wrong.borrow_mut().push(wrong);
        }
    }

    fn step(&self, ui: &Ui<Msg>) {
        let main = os::main_window(TITLE);
        match self.seen.step.get() {
            1 => os::move_to(main, (60, 60)),
            2 => {
                self.check("at first", (true, true));
                self.dialog.open();
            }
            3 => {
                self.check("under a dialog", (false, true));
                // Larger than the dialog has laid itself out for.
                let (left, top, right, bottom) = os::place(main).0;
                os::resize(main, (right - left + 60, bottom - top + 100));
            }
            4 => {
                self.check("in a larger window", (false, true));
                // Asking for it again brings it above everything.
                self.seen.dock.get().set_open("over", true);
            }
            5 => {
                self.check("raised over the dialog", (true, true));
                self.dialog.close();
            }
            6 => {
                self.check("after the dialog", (true, true));
                os::minimize(main, true);
            }
            8 => {
                self.check("minimized", (false, false));
                self.seen.dock.get().set_open("over", false);
                os::minimize(main, false);
            }
            10 => {
                self.check("closed while minimized", (false, true));
                self.seen.finished.set(true);
                ui.quit();
            }
            _ => {}
        }
    }
}

impl App for Watch {
    type Msg = Msg;

    fn update(&mut self, msg: Msg, ui: &mut Ui<Msg>) {
        match msg {
            Msg::Step => {
                self.seen.step.set(self.seen.step.get() + 1);
                self.step(ui);
            }
            Msg::TimedOut => ui.quit(),
            Msg::Go | Msg::Rearranged => {}
        }
    }
}

#[test]
#[ignore = "shows and minimizes its window: needs an interactive desktop; run in the sandbox with --include-ignored"]
fn a_palette_makes_way_for_a_dialog_and_stays_closed_when_the_window_returns() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let seen = Rc::new(Seen::default());
    let shared = Rc::clone(&seen);
    app(TITLE)
        .size(480, 360)
        .backend(Rc::new(D2dBackend::new()))
        .run(move |ui| {
            let palette = |key: &str, x: i32| {
                dock_panel(key, key, column())
                    .size(120, 160)
                    .floating(x, 80)
            };
            let area = dock_area(column())
                .panel(palette("over", 180))
                .panel(palette("beside", 600))
                .detachable()
                .bind(&shared.dock);
            ui.root(column().child(area.fill(1)))?;
            let dialog = Dialog::message(ui, "Saved", "The dialog lies under a palette.")?;
            ui.every(STEP_MS, Msg::Step);
            ui.every(WATCHDOG_MS, Msg::TimedOut);
            Ok(Watch {
                seen: shared,
                dialog,
            })
        })
        .unwrap();
    assert_eq!(*seen.wrong.borrow(), Vec::<String>::new());
    assert!(seen.finished.get(), "the steps did not finish");
}
