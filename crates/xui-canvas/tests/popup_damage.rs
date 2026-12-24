//! A popup's shadow lies outside its node, so closing the popup must repaint
//! that margin too: the window ends as it was before the popup opened. The
//! frames are repainted by damage only, as in a window.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use xui_canvas::{OffscreenBackend, RgbaImage};
use xui_core::Dip;
use xui_core::app::{App, Ui, run_app};
use xui_core::arrange::{LayoutExt, absolute, combo_box, menu_bar};
use xui_core::backend::{Backend, Event, PlatformSpec, WindowId};
use xui_core::message::{Key, Modifiers, MouseButton};
use xui_core::widget::MenuId;

struct Demo;

impl App for Demo {
    type Msg = ();

    fn update(&mut self, _msg: (), _ui: &mut Ui<()>) {}
}

/// Steps the popup's animation to its end, rendering every frame so each one
/// repaints only its own damage.
fn settle(backend: &OffscreenBackend, window: WindowId) -> RgbaImage {
    for _ in 0..20 {
        backend.advance(Duration::from_millis(50));
        backend.inject(window, Event::Frame);
        backend.render(window).expect("a frame");
    }
    backend.render(window).expect("the settled frame")
}

fn click(backend: &OffscreenBackend, window: WindowId, (x, y): (i32, i32)) {
    let (button, modifiers) = (MouseButton::Left, Modifiers::NONE);
    for event in [
        Event::MouseDown {
            x,
            y,
            button,
            modifiers,
        },
        Event::MouseUp {
            x,
            y,
            button,
            modifiers,
        },
    ] {
        backend.inject(window, event);
    }
}

fn escape(backend: &OffscreenBackend, window: WindowId) {
    backend.inject(
        window,
        Event::KeyDown {
            key: Key::ESCAPE,
            modifiers: Modifiers::NONE,
            repeat: 1,
            system: false,
        },
    );
}

fn pixel(image: &RgbaImage, x: usize, y: usize) -> &[u8] {
    &image.pixels[(y * image.width as usize + x) * 4..][..4]
}

/// Opens a popup by clicking `at`, checks that it draws at `last_row` and casts
/// a shadow at `shadow`, closes it, and compares with the window before.
fn opens_and_leaves_no_trace(dpi: u32, at: (i32, i32), last_row: (i32, i32), shadow: (i32, i32)) {
    let backend = Rc::new(OffscreenBackend::with_dpi(dpi));
    let ran = Rc::new(Cell::new(false));
    let run: Rc<dyn Backend> = backend.clone();
    let done = Rc::clone(&ran);
    let px = move |(x, y): (i32, i32)| (x * dpi as i32 / 96, y * dpi as i32 / 96);
    run_app(
        run,
        PlatformSpec::new("popup damage").size(Dip(320.0), Dip(240.0)),
        move |ui| {
            ui.root(
                absolute()
                    .child(
                        menu_bar(|menu| {
                            menu.submenu(MenuId::new(0), "&File", |file| {
                                file.item(MenuId::new(1), "&New");
                                file.item(MenuId::new(2), "&Open");
                            });
                        })
                        .at(0, 0, 320, 28),
                    )
                    .child(combo_box(&["PC", "Mega Drive", "Super Nintendo"]).at(160, 60, 120, 28)),
            )
            .expect("create the window");
            let window = ui.window();
            let script = Rc::clone(&backend);
            backend.set_run_hook(move || {
                let before = settle(&script, window);
                click(&script, window, px(at));
                let open = settle(&script, window);
                for (name, point) in [("last row", last_row), ("shadow", shadow)] {
                    let (x, y) = px(point);
                    let (x, y) = (x as usize, y as usize);
                    assert_ne!(pixel(&open, x, y), pixel(&before, x, y), "{name}");
                }
                escape(&script, window);
                let after = settle(&script, window);
                let left: Vec<_> = (0..before.width as usize * before.height as usize)
                    .filter(|at| before.pixels[at * 4..][..4] != after.pixels[at * 4..][..4])
                    .map(|at| (at % before.width as usize, at / before.width as usize))
                    .collect();
                assert!(
                    left.is_empty(),
                    "{} pixels differ, from {:?} to {:?}",
                    left.len(),
                    left.first(),
                    left.last()
                );
                done.set(true);
            });
            Demo
        },
    )
    .expect("the offscreen app ran");
    assert!(ran.get(), "the script ran");
}

#[test]
fn a_closed_combo_list_leaves_no_trace() {
    for dpi in [96, 120, 144, 192] {
        opens_and_leaves_no_trace(dpi, (200, 74), (170, 156), (220, 162));
    }
}

#[test]
fn a_closed_menu_leaves_no_trace() {
    for dpi in [96, 120, 144, 192] {
        opens_and_leaves_no_trace(dpi, (15, 14), (60, 80), (60, 88));
    }
}
