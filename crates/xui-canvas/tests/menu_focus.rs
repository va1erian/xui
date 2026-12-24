//! A menu gives the keyboard focus back to the node that had it when it closes
//! by a command or Escape, and only then.

use std::cell::Cell;
use std::rc::Rc;

use xui_canvas::OffscreenBackend;
use xui_core::Dip;
use xui_core::app::{App, Ui, run_app};
use xui_core::arrange::{Handle, LayoutExt, absolute, button, combo_box, edit, menu_bar, panel};
use xui_core::backend::{Backend, Event, PlatformSpec, WidgetId, WindowId};
use xui_core::message::{Key, Modifiers, MouseButton};
use xui_core::widget::{Button, ComboBox, Edit, HasText, Menu, MenuId};

/// Points in the window [`session`] builds. The rows are those of the File
/// menu, open under its title.
const FILE: (i32, i32) = (5, 14);
const NEW_ROW: (i32, i32) = (60, 27 + 5 + 12);
const EDIT_BOX: (i32, i32) = (60, 74);
const BUTTON: (i32, i32) = (60, 135);
const COMBO: (i32, i32) = (230, 74);

struct Demo {
    /// A button the app focuses on any command, when set.
    steal: Option<WidgetId>,
    seen: Rc<Cell<u32>>,
}

impl App for Demo {
    type Msg = ();

    fn update(&mut self, _msg: (), ui: &mut Ui<()>) {
        self.seen.set(self.seen.get() + 1);
        if let Some(id) = self.steal {
            ui.focus(id);
        }
    }
}

struct Session {
    backend: Rc<OffscreenBackend>,
    window: WindowId,
    ui: Ui<()>,
    menu: Rc<Menu<()>>,
    edit: Rc<Edit<()>>,
    button: Rc<Button<()>>,
    combo: Rc<ComboBox<()>>,
    commands: Rc<Cell<u32>>,
}

impl Session {
    fn click(&self, (x, y): (i32, i32)) {
        let (button, modifiers) = (MouseButton::Left, Modifiers::NONE);
        for event in [
            Event::MouseMove { x, y, modifiers },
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
            self.backend.inject(self.window, event);
        }
        self.backend.pump(self.window);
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
        self.backend.pump(self.window);
    }

    fn holder(&self) -> Option<WidgetId> {
        self.backend.focus_holder(self.window)
    }

    fn bar(&self) -> WidgetId {
        self.menu.id().expect("a bar")
    }

    /// Focuses the edit box and opens the File menu with the pointer.
    fn open_from_the_box(&self) {
        self.click(EDIT_BOX);
        assert_eq!(self.holder(), Some(self.edit.id()));
        self.click(FILE);
        assert!(self.menu.is_open());
    }

    fn assert_back_in_the_box(&self) {
        assert!(!self.menu.is_open());
        assert_eq!(self.holder(), Some(self.edit.id()));
        let before = self.edit.text();
        self.backend.inject(self.window, Event::Char('x'));
        assert_eq!(self.edit.text().len(), before.len() + 1, "typing works");
    }
}

/// Runs `script` against a window with File and Edit menus, a text box, a
/// button and a combo box. With `steal`, the app focuses the button on every
/// command.
fn session_with(steal: bool, script: impl FnOnce(&Session) + 'static) {
    let backend = Rc::new(OffscreenBackend::new());
    let ran = Rc::new(Cell::new(false));
    let run: Rc<dyn Backend> = backend.clone();
    let done = Rc::clone(&ran);
    run_app(
        run,
        PlatformSpec::new("menu focus").size(Dip(320.0), Dip(240.0)),
        move |ui| {
            let (menu, text, other, combo) =
                (Handle::new(), Handle::new(), Handle::new(), Handle::new());
            ui.root(
                absolute()
                    .child(
                        menu_bar(|m| {
                            m.submenu(MenuId::new(0), "&File", |f| {
                                f.item(MenuId::new(1), "&New");
                                f.submenu(MenuId::new(2), "&More", |s| {
                                    s.item(MenuId::new(3), "&Deep");
                                });
                                f.check(MenuId::new(4), "&Wrap", false);
                            });
                            m.submenu(MenuId::new(5), "&Edit", |f| {
                                f.item(MenuId::new(6), "&Copy");
                            });
                        })
                        .on_select(|_| ())
                        .bind(&menu)
                        .at(0, 0, 320, 28),
                    )
                    .child(edit().bind(&text).at(20, 60, 160, 28))
                    .child(button("Other").bind(&other).at(20, 120, 100, 30))
                    .child(combo_box(&["One", "Two"]).bind(&combo).at(200, 60, 100, 28)),
            )
            .expect("create the window");
            let seen = Rc::new(Cell::new(0));
            let session = Session {
                backend: Rc::clone(&backend),
                window: ui.window(),
                ui: ui.clone(),
                menu: menu.get(),
                edit: text.get(),
                button: other.get(),
                combo: combo.get(),
                commands: Rc::clone(&seen),
            };
            let steal = steal.then(|| session.button.id());
            backend.set_run_hook(move || {
                script(&session);
                done.set(true);
            });
            Demo { steal, seen }
        },
    )
    .expect("the offscreen app ran");
    assert!(ran.get(), "the script ran");
}

fn session(script: impl FnOnce(&Session) + 'static) {
    session_with(false, script);
}

#[test]
fn a_command_by_key_gives_the_focus_back() {
    session(|s| {
        s.open_from_the_box();
        s.key(Key::RETURN);
        assert_eq!(s.commands.get(), 1);
        s.assert_back_in_the_box();
    });
}

#[test]
fn a_command_by_pointer_gives_the_focus_back() {
    session(|s| {
        s.open_from_the_box();
        s.click(NEW_ROW);
        assert_eq!(s.commands.get(), 1);
        s.assert_back_in_the_box();
    });
}

#[test]
fn a_toggle_and_a_mnemonic_give_the_focus_back() {
    session(|s| {
        s.open_from_the_box();
        s.backend.inject(s.window, Event::Char('w'));
        assert!(s.menu.is_checked(MenuId::new(4)));
        s.assert_back_in_the_box();
    });
}

#[test]
fn escape_gives_the_focus_back() {
    session(|s| {
        s.open_from_the_box();
        s.key(Key::ESCAPE);
        s.assert_back_in_the_box();
    });
}

#[test]
fn a_submenu_command_gives_the_focus_back() {
    session(|s| {
        s.open_from_the_box();
        for key in [Key::DOWN, Key::RIGHT, Key::RETURN] {
            s.key(key);
        }
        assert_eq!(s.commands.get(), 1);
        s.assert_back_in_the_box();
    });
}

#[test]
fn swapping_titles_keeps_the_way_back() {
    session(|s| {
        s.open_from_the_box();
        // Left to the bar, Right to the Edit title, Down to open it.
        for key in [Key::LEFT, Key::RIGHT, Key::DOWN] {
            s.key(key);
        }
        assert!(s.menu.is_open());
        s.key(Key::RETURN);
        assert_eq!(s.commands.get(), 1);
        s.assert_back_in_the_box();
    });
}

#[test]
fn escape_on_the_bar_gives_the_focus_back() {
    session(|s| {
        s.open_from_the_box();
        s.key(Key::LEFT);
        assert_eq!(s.holder(), Some(s.bar()));
        s.key(Key::ESCAPE);
        s.assert_back_in_the_box();
    });
}

#[test]
fn opening_from_the_keyboard_gives_the_focus_back() {
    session(|s| {
        s.click(EDIT_BOX);
        s.ui.focus(s.bar());
        s.key(Key::DOWN);
        assert!(s.menu.is_open());
        s.key(Key::ESCAPE);
        s.assert_back_in_the_box();
    });
}

#[test]
fn opening_from_code_and_closing_from_code_give_the_focus_back() {
    session(|s| {
        s.click(EDIT_BOX);
        s.menu.show_context(100, 100);
        assert!(s.menu.is_open());
        s.menu.close();
        s.assert_back_in_the_box();
        s.menu.show_context(100, 100);
        // Into the File submenu, then its first command.
        s.key(Key::RETURN);
        s.key(Key::RETURN);
        s.assert_back_in_the_box();
    });
}

#[test]
fn a_handler_that_moves_the_focus_wins() {
    session_with(true, |s| {
        s.open_from_the_box();
        s.key(Key::RETURN);
        assert_eq!(s.holder(), Some(s.button.id()));
    });
}

#[test]
fn a_press_elsewhere_keeps_the_focus_where_it_went() {
    session(|s| {
        s.open_from_the_box();
        s.click(BUTTON);
        assert!(!s.menu.is_open());
        assert_eq!(s.holder(), Some(s.button.id()));
    });
}

#[test]
fn a_node_that_can_no_longer_take_the_focus_leaves_it_on_the_bar() {
    type Spoil = fn(&Session);
    let spoils: [Spoil; 3] = [
        |s| s.ui.destroy(s.edit.id()),
        |s| s.ui.set_visible(s.edit.id(), false),
        |s| s.ui.set_enabled(s.edit.id(), false),
    ];
    for spoil in spoils {
        session(move |s| {
            s.open_from_the_box();
            spoil(s);
            s.key(Key::ESCAPE);
            assert_eq!(s.holder(), Some(s.bar()));
        });
    }
}

#[test]
fn with_nothing_focused_before_the_bar_keeps_the_focus() {
    session(|s| {
        s.click(FILE);
        s.key(Key::ESCAPE);
        assert_eq!(s.holder(), Some(s.bar()));
    });
}

#[test]
fn a_dismissed_menu_leaves_no_way_back_to_a_stale_node() {
    session(|s| {
        s.open_from_the_box();
        s.click(BUTTON);
        s.click(FILE);
        s.key(Key::ESCAPE);
        assert_eq!(s.holder(), Some(s.button.id()));
    });
}

#[test]
fn a_menu_opened_over_a_combo_list_returns_to_the_box() {
    session(|s| {
        s.click(COMBO);
        assert!(s.combo.is_open());
        s.click(FILE);
        assert!(!s.combo.is_open());
        s.key(Key::ESCAPE);
        assert_eq!(s.holder(), Some(s.combo.id()));
    });
}

#[test]
fn a_box_in_a_container_gets_the_focus_back() {
    let backend = Rc::new(OffscreenBackend::new());
    let ran = Rc::new(Cell::new(false));
    let run: Rc<dyn Backend> = backend.clone();
    let done = Rc::clone(&ran);
    run_app(
        run,
        PlatformSpec::new("menu focus").size(Dip(320.0), Dip(240.0)),
        move |ui| {
            let (menu, text) = (Handle::<Menu<()>>::new(), Handle::<Edit<()>>::new());
            ui.root(
                absolute()
                    .child(
                        menu_bar(|m| {
                            m.submenu(MenuId::new(0), "&File", |f| {
                                f.item(MenuId::new(1), "&New");
                            });
                        })
                        .bind(&menu)
                        .at(0, 0, 320, 28),
                    )
                    .child(
                        panel(absolute().child(edit().bind(&text).at(0, 0, 160, 28)))
                            .at(10, 50, 200, 100),
                    ),
            )
            .expect("create the window");
            let (window, ui) = (ui.window(), ui.clone());
            let driven = Rc::clone(&backend);
            backend.set_run_hook(move || {
                ui.focus(text.get().id());
                menu.get().show_context(100, 100);
                driven.inject(
                    window,
                    Event::KeyDown {
                        key: Key::ESCAPE,
                        modifiers: Modifiers::NONE,
                        repeat: 1,
                        system: false,
                    },
                );
                assert_eq!(driven.focus_holder(window), Some(text.get().id()));
                done.set(true);
            });
            Demo {
                steal: None,
                seen: Rc::default(),
            }
        },
    )
    .expect("the offscreen app ran");
    assert!(ran.get(), "the script ran");
}

#[test]
fn a_press_on_bare_window_gives_the_focus_back() {
    session(|s| {
        s.open_from_the_box();
        s.click((310, 230));
        s.assert_back_in_the_box();
    });
}
