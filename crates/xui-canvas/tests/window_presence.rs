//! The real widgets when the pointer or the activation leaves the window: a
//! hover ends, a drag goes on, a list closes with the activation, and the
//! focused widget looks and works as before.

use std::cell::Cell;
use std::rc::Rc;

use xui_canvas::OffscreenBackend;
use xui_core::app::{App, Ui, run_app};
use xui_core::arrange::{
    Handle, Layout, LayoutExt, absolute, button, checkbox, combo_box, edit, grid_view, hyperlink,
    icon_view, list, menu_bar, multiline_edit, number_field, radio_group, slider, tabs,
    text_toolbar, toggle_button, tree_view,
};
use xui_core::backend::{Backend, Event, PlatformSpec, WidgetId, WindowId};
use xui_core::message::{Key, Modifiers, MouseButton};
use xui_core::{Dip, HasText, Image};

const LOST: Event = activate(false);

const fn activate(active: bool) -> Event {
    Event::Activate {
        active,
        minimized: false,
    }
}

/// Counts the messages the widgets raise.
struct Counter(Rc<Cell<usize>>);

impl App for Counter {
    type Msg = ();

    fn update(&mut self, _msg: (), _ui: &mut Ui<()>) {
        self.0.set(self.0.get() + 1);
    }
}

struct Session {
    backend: Rc<OffscreenBackend>,
    window: WindowId,
    messages: Rc<Cell<usize>>,
}

impl Session {
    fn inject(&self, event: Event) {
        self.backend.inject(self.window, event);
    }

    fn move_to(&self, x: i32, y: i32) {
        let modifiers = Modifiers::NONE;
        self.inject(Event::MouseMove { x, y, modifiers });
    }

    fn press(&self, x: i32, y: i32) {
        let (button, modifiers) = (MouseButton::Left, Modifiers::NONE);
        self.inject(Event::MouseDown {
            x,
            y,
            button,
            modifiers,
        });
    }

    fn release(&self, x: i32, y: i32) {
        let (button, modifiers) = (MouseButton::Left, Modifiers::NONE);
        self.inject(Event::MouseUp {
            x,
            y,
            button,
            modifiers,
        });
    }

    fn tab(&self) {
        self.inject(Event::KeyDown {
            key: Key::TAB,
            modifiers: Modifiers::NONE,
            repeat: 1,
            system: false,
        });
    }

    fn holder(&self) -> Option<WidgetId> {
        self.backend.focus_holder(self.window)
    }

    fn picture(&self) -> Image {
        self.backend.capture(self.window).expect("a picture")
    }
}

/// Runs `script` against a window that shows `layout`.
fn session(layout: Layout<()>, script: impl FnOnce(&Session) + 'static) {
    let backend = Rc::new(OffscreenBackend::new());
    let ran = Rc::new(Cell::new(false));
    let done = Rc::clone(&ran);
    run_app(
        backend.clone(),
        PlatformSpec::new("window presence").size(Dip(700.0), Dip(600.0)),
        move |ui| {
            ui.root(layout).expect("create the window");
            // Built before the script, as the app is in a real session.
            let messages = Rc::new(Cell::new(0));
            let app = Counter(Rc::clone(&messages));
            backend.set_run_hook({
                let (backend, window) = (Rc::clone(&backend), ui.window());
                move || {
                    script(&Session {
                        backend,
                        window,
                        messages,
                    });
                    done.set(true);
                }
            });
            app
        },
    )
    .expect("the offscreen app ran");
    assert!(ran.get(), "the script ran");
}

#[test]
fn a_hovered_button_goes_back_to_rest_when_the_pointer_leaves_the_window() {
    let layout = absolute().child(button("Hover").on_click(()).at(10, 10, 100, 28));
    session(layout, |s| {
        let rest = s.picture();
        s.move_to(40, 20);
        assert_ne!(s.picture(), rest, "the hover shows");
        s.inject(Event::MouseLeave);
        assert_eq!(s.picture(), rest);
    });
}

#[test]
fn a_slider_drag_goes_on_outside_the_window() {
    let handle = Handle::new();
    let bound = slider(0.0, 100.0).bind(&handle).at(10, 10, 200, 28);
    session(absolute().child(bound), move |s| {
        let slider = handle.get();
        s.press(60, 24);
        s.inject(Event::MouseLeave);
        s.move_to(600, 24);
        assert_eq!(slider.value(), 100.0, "the drag still follows");
        s.release(600, 24);
        s.move_to(60, 24);
        assert_eq!(slider.value(), 100.0, "the release ended it");
    });
}

#[test]
fn an_open_list_closes_with_the_activation_and_the_box_keeps_the_focus() {
    let handle = Handle::new();
    let bound = combo_box(&["One", "Two"]).bind(&handle).at(10, 10, 150, 28);
    session(absolute().child(bound), move |s| {
        let combo = handle.get();
        s.press(60, 24);
        s.release(60, 24);
        assert!(combo.is_open());
        s.inject(Event::MouseLeave);
        assert!(combo.is_open(), "leaving the window does not close it");
        s.inject(LOST);
        assert!(!combo.is_open());
        assert_eq!(s.holder(), Some(combo.id()));
        s.inject(activate(true));
        assert!(!combo.is_open(), "coming back does not open it");
        s.press(60, 24);
        assert!(combo.is_open());
    });
}

#[test]
fn an_edit_types_on_after_the_window_was_away() {
    let handle = Handle::new();
    session(
        absolute().child(edit().bind(&handle).at(10, 10, 150, 28)),
        move |s| {
            let edit = handle.get();
            s.press(60, 24);
            s.release(60, 24);
            s.inject(Event::Char('a'));
            s.inject(LOST);
            s.inject(activate(true));
            s.inject(Event::Char('b'));
            assert_eq!(edit.text(), "ab");
        },
    );
}

/// No widget reacts to the activation: whichever has the focus, its picture
/// and the app's state stay as they are.
#[test]
fn activation_changes_nothing_in_the_focused_widget() {
    let layout = absolute()
        .child(menu_bar(|_| {}).at(0, 0, 700, 24))
        .child(button("Button").on_click(()).at(10, 40, 120, 28))
        .child(checkbox("Check").on_toggle(|_| ()).at(10, 80, 120, 28))
        .child(
            toggle_button("Toggle")
                .on_toggle(|_| ())
                .at(10, 120, 120, 28),
        )
        .child(hyperlink("Link").on_click(()).at(10, 160, 120, 28))
        .child(edit().on_change(|_| ()).at(10, 200, 120, 28))
        .child(
            number_field(0.0, 9.0, 1.0)
                .on_change(|_| ())
                .at(10, 240, 120, 28),
        )
        .child(slider(0.0, 9.0).on_change(|_| ()).at(10, 280, 120, 28))
        .child(
            combo_box(&["One", "Two"])
                .on_select(|_| ())
                .at(10, 320, 120, 28),
        )
        .child(radio_group(&["A", "B"]).at(10, 360, 120, 60))
        .child(multiline_edit().on_change(|_| ()).at(150, 40, 200, 100))
        .child(list().on_select(|_| ()).at(150, 160, 200, 100))
        .child(tree_view().at(150, 280, 200, 100))
        .child(grid_view(&["One", "Two"]).at(370, 40, 300, 150))
        .child(icon_view(&["One", "Two"]).at(370, 210, 300, 150))
        .child(text_toolbar(&["Cut", "Copy"]).at(370, 380, 300, 32))
        .child(tabs().at(370, 430, 300, 100));
    session(layout, |s| {
        let mut visited = Vec::new();
        loop {
            s.tab();
            let holder = s.holder().expect("Tab focuses a widget");
            if visited.contains(&holder) {
                break;
            }
            let (before, count) = (s.picture(), s.messages.get());
            for event in [LOST, activate(true)] {
                s.inject(event);
                assert_eq!(s.holder(), Some(holder));
                assert_eq!(
                    s.picture(),
                    before,
                    "{holder:?} looks different after {event:?}"
                );
                assert_eq!(s.messages.get(), count);
            }
            visited.push(holder);
        }
        let count = visited.len();
        assert!(count >= 10, "only {count} widgets took the focus");
    });
}
