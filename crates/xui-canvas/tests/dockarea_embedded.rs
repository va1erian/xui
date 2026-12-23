//! Apps embedded in the panels and the middle of a [`DockArea`]: what happens
//! inside one keeps the floating panels in order like anything else does.

use std::cell::Cell;
use std::rc::Rc;

use xui_canvas::snapshot::{Snapshot, Stage, render_with};
use xui_core::app::{App, Embedded, Ui};
use xui_core::arrange::build;
use xui_core::prelude::*;
use xui_core::{Point, Rect};

/// An app that fills its place with a button, which it may replace with a new
/// one each time it is pressed.
struct Guest {
    page: Handle<Panel<()>>,
    presses: Rc<Cell<u32>>,
    renews: bool,
}

fn page() -> Layout<()> {
    column().child(button("Guest").on_click(()).fill(1))
}

impl App for Guest {
    type Msg = ();

    fn update(&mut self, (): (), _ui: &mut Ui<()>) {
        self.presses.set(self.presses.get() + 1);
        if self.renews {
            self.page.get().set_layout(page()).unwrap();
        }
    }
}

struct Host;

impl App for Host {
    type Msg = ();

    fn update(&mut self, (): (), _ui: &mut Ui<()>) {}
}

/// What the tests look at from outside the apps.
#[derive(Clone, Default)]
struct Window {
    dock: Handle<DockArea<()>>,
    /// The apps in the middle, in "a" and in "b".
    guests: [Handle<Embedded<(), ()>>; 3],
    /// The panel that fills each of them.
    pages: [Handle<Panel<()>>; 3],
    presses: [Rc<Cell<u32>>; 3],
}

impl Window {
    /// The app `at`, filling what it is put in. The one in the middle renews
    /// its content.
    fn guest(&self, at: usize) -> Layout<()> {
        let (page_handle, presses) = (self.pages[at].clone(), Rc::clone(&self.presses[at]));
        let guest = build(move |ui: &Ui<()>| {
            ui.embed(move |ui: &mut Ui<()>| {
                let content = panel(page()).plain().bind(&page_handle);
                ui.root(column().child(content.fill(1))).unwrap();
                Guest {
                    page: page_handle,
                    presses,
                    renews: at == 0,
                }
            })
        });
        column().child(guest.bind(&self.guests[at]).fill(1))
    }

    fn presses(&self) -> [u32; 3] {
        [0, 1, 2].map(|at| self.presses[at].get())
    }
}

/// Runs `step` with an app in the middle and in two floating panels, "a" at
/// x 100..240 and "b", in front, at x 180..320, both at y 100..220.
fn run(step: impl FnOnce(&Stage<'_, ()>, &Window) + 'static) {
    let window = Window::default();
    let app = window.clone();
    render_with(
        Snapshot::new(Dip(600.0), Dip(400.0)),
        move |ui| {
            let float = |key, at, x: f32| {
                dock_panel(key, key, app.guest(at))
                    .floating(x, 100.0)
                    .size(140, 120)
            };
            let area = dock_area(app.guest(0))
                .panel(float("a", 1, 100.0))
                .panel(float("b", 2, 180.0))
                .bind(&app.dock);
            ui.root(column().child(area.fill(1)))?;
            Ok(Host)
        },
        move |stage| {
            window
                .dock
                .get()
                .float("b", [180.0, 100.0, 140.0, 120.0].map(Dip));
            step(stage, &window);
        },
    )
    .expect("the window renders");
}

#[test]
fn pressing_in_an_embedded_app_brings_its_panel_to_the_front() {
    run(|stage, window| {
        stage.click(210, 180);
        assert_eq!(window.presses(), [0, 0, 1], "b is in front");
        stage.click(120, 180);
        stage.click(210, 180);
        assert_eq!(window.presses(), [0, 2, 1], "a came up");
    });
}

#[test]
fn what_an_embedded_app_creates_goes_under_the_panels_that_float() {
    run(|stage, window| {
        stage.click(500, 350);
        stage.click(210, 180);
        assert_eq!(window.presses(), [1, 0, 1]);
    });
}

#[test]
fn an_embedded_app_measures_from_its_own_corner() {
    run(|stage, window| {
        let (guest, page) = (window.guests[2].get(), window.pages[2].get());
        let outside = stage.ui().window_bounds(guest.id());
        assert!(outside.contains(Point::new(210, 180)));
        let inside = page.ui().window_bounds(page.id());
        assert_eq!(inside, Rect::from_size(outside.size()));
        assert_eq!(inside, page.ui().client_rect());
    });
}
