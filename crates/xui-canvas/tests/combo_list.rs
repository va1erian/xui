//! A combo box's list too long for the window: it opens on the side with more
//! room, cut to whole rows, and scrolls with the wheel and the arrows.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use xui_canvas::{OffscreenBackend, RgbaImage};
use xui_core::Dip;
use xui_core::app::{App, Ui, run_app};
use xui_core::arrange::{Handle, LayoutExt, absolute, combo_box, panel};
use xui_core::backend::{Backend, Event, PlatformSpec, WidgetId, WindowId};
use xui_core::geometry::Rect;
use xui_core::message::{Key, Modifiers, MouseButton};
use xui_core::widget::ComboBox;

/// A row's height at 96 dpi.
const ROW: i32 = 24;
const ITEMS: usize = 30;

struct Demo;

impl App for Demo {
    type Msg = ();

    fn update(&mut self, _msg: (), _ui: &mut Ui<()>) {}
}

struct Session {
    backend: Rc<OffscreenBackend>,
    window: WindowId,
    combo: Rc<ComboBox<()>>,
    chosen: Rc<RefCell<Vec<usize>>>,
}

impl Session {
    fn inject(&self, event: Event) {
        self.backend.inject(self.window, event);
    }

    fn click(&self, (x, y): (i32, i32)) {
        let (button, modifiers) = (MouseButton::Left, Modifiers::NONE);
        self.inject(Event::MouseDown {
            x,
            y,
            button,
            modifiers,
        });
        self.inject(Event::MouseUp {
            x,
            y,
            button,
            modifiers,
        });
    }

    fn key(&self, key: Key) {
        self.inject(Event::KeyDown {
            key,
            modifiers: Modifiers::NONE,
            repeat: 1,
            system: false,
        });
    }

    fn wheel(&self, delta: i16, (x, y): (i32, i32)) {
        self.inject(Event::MouseWheel {
            delta,
            horizontal: false,
            x,
            y,
            modifiers: Modifiers::NONE,
        });
    }

    /// Steps the list's animation and renders the window.
    fn frames(&self, count: u32, step: u64) -> RgbaImage {
        for _ in 0..count {
            self.backend.advance(Duration::from_millis(step));
            self.inject(Event::Frame);
            self.backend.render(self.window).expect("a frame");
        }
        self.backend.render(self.window).expect("a frame")
    }

    /// The open list, which holds the focus.
    fn list(&self) -> WidgetId {
        let holder = self.backend.focus_holder(self.window).expect("a holder");
        assert_ne!(holder, self.combo.id(), "the list is open");
        holder
    }

    /// The list's rectangle in the window.
    fn list_rect(&self) -> Rect {
        let mut id = self.list();
        let mut rect = self.backend.bounds(id);
        while let Some(parent) = self.backend.parent(id) {
            let origin = self.backend.bounds(parent);
            rect = rect.offset(origin.left, origin.top);
            id = parent;
        }
        rect
    }

    /// Clicks the `row`th row in view and returns the item it chose.
    fn pick(&self, row: i32) -> usize {
        let rect = self.list_rect();
        self.click((rect.left + 20, rect.top + row * ROW + ROW / 2));
        self.combo.selected()
    }
}

/// Runs `script` against a window 240 high with a combo box of `ITEMS` items at
/// `(10, top)`, inside a panel at `(40, 30)` when `nested`.
fn session(top: i32, nested: bool, script: impl FnOnce(&Session) + 'static) {
    let backend = Rc::new(OffscreenBackend::new());
    let ran = Rc::new(Cell::new(false));
    let run: Rc<dyn Backend> = backend.clone();
    let done = Rc::clone(&ran);
    run_app(
        run,
        PlatformSpec::new("combo list").size(Dip(320.0), Dip(240.0)),
        move |ui| {
            let items: Vec<String> = (0..ITEMS).map(|i| format!("Item {i}")).collect();
            let items: Vec<&str> = items.iter().map(String::as_str).collect();
            let combo = Handle::new();
            let chosen = Rc::new(RefCell::new(Vec::new()));
            let log = Rc::clone(&chosen);
            let field = combo_box(&items)
                .on_select(move |index| log.borrow_mut().push(index))
                .bind(&combo);
            let root = if nested {
                absolute().child(
                    panel(absolute().child(field.at(10, top - 30, 150, 28))).at(40, 30, 200, 200),
                )
            } else {
                absolute().child(field.at(10, top, 150, 28))
            };
            ui.root(root).expect("create the window");
            let session = Session {
                backend: Rc::clone(&backend),
                window: ui.window(),
                combo: combo.get(),
                chosen,
            };
            backend.set_run_hook(move || {
                script(&session);
                done.set(true);
            });
            Demo
        },
    )
    .expect("the offscreen app ran");
    assert!(ran.get(), "the script ran");
}

fn pixel(image: &RgbaImage, x: i32, y: i32) -> &[u8] {
    &image.pixels[(y as usize * image.width as usize + x as usize) * 4..][..4]
}

/// A point on the field at `(10, top)`.
fn field(top: i32) -> (i32, i32) {
    (40, top + 14)
}

#[test]
fn a_long_list_below_is_cut_to_whole_rows() {
    session(10, false, |s| {
        s.click(field(10));
        // 202 below the field hold 8 rows.
        assert_eq!(s.list_rect(), Rect::new(10, 38, 160, 38 + 8 * ROW));
    });
}

#[test]
fn a_long_list_opens_upward_where_there_is_more_room() {
    session(200, false, |s| {
        s.click(field(200));
        assert_eq!(s.list_rect(), Rect::new(10, 200 - 8 * ROW, 160, 200));
        assert_eq!(s.pick(7), 7);
        assert_eq!(*s.chosen.borrow(), [7]);
    });
}

#[test]
fn a_list_in_a_container_is_placed_against_the_window() {
    session(200, true, |s| {
        s.click((80, 214));
        assert_eq!(s.list_rect(), Rect::new(50, 200 - 8 * ROW, 200, 200));
    });
}

#[test]
fn the_wheel_scrolls_and_a_press_chooses_the_row_in_view() {
    session(10, false, |s| {
        s.click(field(10));
        s.wheel(-120, (40, 100));
        assert_eq!(s.pick(0), 3);
        s.click(field(10));
        // It opens showing the selection, here without scrolling.
        assert_eq!(s.pick(0), 0);
        s.click(field(10));
        for _ in 0..20 {
            s.wheel(-1, (40, 100));
        }
        assert_eq!(s.pick(7), ITEMS - 1, "the wheel stops at the last row");
    });
}

#[test]
fn arrows_keep_the_selection_in_view_and_opening_shows_it() {
    session(10, false, |s| {
        s.click(field(10));
        for _ in 0..12 {
            s.key(Key::DOWN);
        }
        assert_eq!(s.pick(7), 12, "scrolled just far enough");
        s.combo.select(20);
        s.click(field(10));
        assert_eq!(s.pick(7), 20);
        s.click(field(10));
        s.wheel(120, (40, 100));
        s.key(Key::UP);
        // Rows 10 to 17 were in view when 19 was selected.
        assert_eq!(s.pick(0), 12, "the arrow brought the row back into view");
    });
}

#[test]
fn arrowing_up_past_the_first_row_in_view_scrolls_back() {
    session(10, false, |s| {
        s.click(field(10));
        for _ in 0..15 {
            s.key(Key::DOWN);
        }
        for _ in 0..10 {
            s.key(Key::UP);
        }
        assert_eq!(s.combo.selected(), 5);
        s.wheel(0, (40, 100));
        assert_eq!(s.pick(0), 5, "the selected row is the first in view");
    });
}

#[test]
fn a_scrolled_list_paints_nothing_outside_itself() {
    session(10, false, |s| {
        let before = s.frames(20, 50);
        s.click(field(10));
        s.wheel(-120, (40, 100));
        let open = s.frames(20, 50);
        let list = s.list_rect();
        // Below the shadow's 8 pixel margin the window is untouched.
        for y in list.bottom + 8..240 {
            for x in 0..320 {
                assert_eq!(pixel(&open, x, y), pixel(&before, x, y), "({x}, {y})");
            }
        }
        // The thumb shows there is more.
        let thumb = (list.right - 4, list.top + 30);
        assert_ne!(
            pixel(&open, thumb.0, thumb.1),
            pixel(&open, list.right - 20, thumb.1)
        );
    });
}

#[test]
fn an_upward_list_unrolls_from_the_field() {
    session(200, false, |s| {
        s.frames(1, 0);
        s.click(field(200));
        let start = s.list_rect();
        assert_eq!(start.bottom, 200);
        assert!(start.height() < 8 * ROW, "{start:?}");
        s.frames(1, 20);
        let part = s.list_rect();
        assert_eq!(part.bottom, 200);
        assert!(part.height() > start.height(), "{part:?}");
        // A press mid-way takes the row drawn there: the last one is nearest
        // the field.
        s.click((40, 200 - ROW / 2));
        assert_eq!(s.combo.selected(), 7);
    });
}
