//! A combo box's list closes when the user presses anywhere outside it, on the
//! canvas backend, where a press moves the keyboard focus before it arrives.
//! A press on a row does too, and must still choose the row.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use xui_canvas::OffscreenBackend;
use xui_core::Dip;
use xui_core::app::{App, Ui, run_app};
use xui_core::arrange::{Handle, LayoutExt, absolute, button, combo_box};
use xui_core::backend::{Backend, Event, PlatformSpec, WidgetId, WindowId};
use xui_core::message::{Key, Modifiers, MouseButton};
use xui_core::widget::ComboBox;

/// Points in the window [`session`] builds: the field, the list's second row,
/// the button and the bare window.
const FIELD: (i32, i32) = (60, 24);
const SECOND_ROW: (i32, i32) = (60, 38 + 24 + 12);
const BUTTON: (i32, i32) = (250, 24);
const BARE: (i32, i32) = (250, 200);

struct Demo;

impl App for Demo {
    type Msg = usize;

    fn update(&mut self, _msg: usize, _ui: &mut Ui<usize>) {}
}

/// What a script drives.
struct Session {
    backend: Rc<OffscreenBackend>,
    window: WindowId,
    combo: Rc<ComboBox<usize>>,
    chosen: Rc<RefCell<Vec<usize>>>,
}

impl Session {
    fn press(&self, (x, y): (i32, i32), button: MouseButton) {
        let modifiers = Modifiers::NONE;
        self.backend.inject(
            self.window,
            Event::MouseDown {
                x,
                y,
                button,
                modifiers,
            },
        );
        self.backend.inject(
            self.window,
            Event::MouseUp {
                x,
                y,
                button,
                modifiers,
            },
        );
    }

    fn click(&self, at: (i32, i32)) {
        self.press(at, MouseButton::Left);
    }

    fn key(&self, key: Key) {
        self.backend.inject(
            self.window,
            Event::KeyDown {
                key,
                modifiers: Modifiers::NONE,
                repeat: 1,
                system: false,
            },
        );
    }

    fn holder(&self) -> Option<WidgetId> {
        self.backend.focus_holder(self.window)
    }

    /// The open list holds the focus, so the field does not.
    fn is_open(&self) -> bool {
        self.holder().is_some_and(|id| {
            id != self.combo.id() && self.backend.bounds(id).top == self.field_bottom()
        })
    }

    fn field_bottom(&self) -> i32 {
        self.backend.bounds(self.combo.id()).bottom
    }
}

/// Runs `script` against a window with a three-item combo box at the top left
/// and a button beside it; the rest of the window is empty.
fn session(script: impl FnOnce(&Session) + 'static) {
    let backend = Rc::new(OffscreenBackend::new());
    let ran = Rc::new(Cell::new(false));
    let run: Rc<dyn Backend> = backend.clone();
    let ran_for_make = Rc::clone(&ran);
    run_app(
        run,
        PlatformSpec::new("combo dismiss").size(Dip(320.0), Dip(240.0)),
        move |ui| {
            let combo = Handle::new();
            let chosen = Rc::new(RefCell::new(Vec::new()));
            let log = Rc::clone(&chosen);
            ui.root(
                absolute()
                    .child(
                        combo_box(&["PC", "Mega Drive", "Super Nintendo"])
                            .on_select(move |index| {
                                log.borrow_mut().push(index);
                                index
                            })
                            .bind(&combo)
                            .at(10, 10, 150, 28),
                    )
                    .child(button("Other").at(200, 10, 100, 28)),
            )
            .expect("create the window");
            script(&Session {
                backend,
                window: ui.window(),
                combo: combo.get(),
                chosen,
            });
            ran_for_make.set(true);
            Demo
        },
    )
    .expect("the offscreen app ran");
    assert!(ran.get(), "the script ran");
}

#[test]
fn a_press_on_a_row_chooses_it_and_the_next_key_goes_to_the_box() {
    session(|s| {
        s.click(FIELD);
        assert!(s.is_open());
        s.click(SECOND_ROW);
        assert_eq!(s.combo.selected(), 1);
        assert_eq!(*s.chosen.borrow(), [1]);
        // Off the box, so `on_select` can tell a click from arrowing.
        assert_ne!(s.holder(), Some(s.combo.id()));
        s.key(Key::DOWN);
        assert_eq!(*s.chosen.borrow(), [1, 2]);
        assert_eq!(s.holder(), Some(s.combo.id()));
    });
}

#[test]
fn a_press_on_bare_window_after_a_row_click_leaves_the_keys_to_the_box() {
    session(|s| {
        s.click(FIELD);
        s.click(SECOND_ROW);
        s.click(BARE);
        assert_eq!(s.holder(), Some(s.combo.id()));
        s.key(Key::DOWN);
        assert_eq!(*s.chosen.borrow(), [1, 2]);
    });
}

#[test]
fn tab_after_a_row_click_returns_to_the_box() {
    session(|s| {
        s.click(FIELD);
        s.click(SECOND_ROW);
        s.key(Key::TAB);
        assert_eq!(s.holder(), Some(s.combo.id()));
    });
}

#[test]
fn a_press_on_bare_window_closes_the_list() {
    session(|s| {
        s.click(FIELD);
        s.click(BARE);
        assert_eq!(s.holder(), Some(s.combo.id()), "typing carries on");
        // A closed list takes no press where it was.
        s.click(SECOND_ROW);
        assert!(s.chosen.borrow().is_empty());
        assert_eq!(s.combo.selected(), 0);
    });
}

#[test]
fn a_press_on_another_widget_closes_the_list_and_keeps_its_focus() {
    session(|s| {
        s.click(FIELD);
        s.click(BUTTON);
        let holder = s.holder();
        assert!(!s.is_open());
        assert_ne!(holder, Some(s.combo.id()), "the button took the focus");
        s.click(SECOND_ROW);
        assert!(s.chosen.borrow().is_empty());
    });
}

#[test]
fn a_press_on_the_field_closes_the_open_list() {
    session(|s| {
        for button in [MouseButton::Left, MouseButton::Right] {
            s.click(FIELD);
            assert!(s.is_open());
            s.press(FIELD, button);
            assert_eq!(s.holder(), Some(s.combo.id()));
            s.click(SECOND_ROW);
            assert!(s.chosen.borrow().is_empty(), "{button:?} closed it");
            assert!(!s.is_open());
        }
    });
}

#[test]
fn the_open_list_takes_the_keys_and_gives_the_focus_back() {
    session(|s| {
        for close in [Key::RETURN, Key::ESCAPE, Key::TAB] {
            s.click(FIELD);
            assert!(s.is_open());
            s.key(close);
            assert_eq!(s.holder(), Some(s.combo.id()), "{close:?} closed it");
        }
        s.click(FIELD);
        s.key(Key::DOWN);
        s.key(Key::DOWN);
        assert!(s.is_open(), "the arrows leave it open");
        assert_eq!(*s.chosen.borrow(), [1, 2]);
    });
}

#[test]
fn disabling_the_box_closes_its_list() {
    session(|s| {
        s.click(FIELD);
        s.combo.set_enabled(false);
        assert!(!s.is_open());
        s.combo.set_enabled(true);
        s.click(SECOND_ROW);
        assert!(s.chosen.borrow().is_empty());
    });
}
