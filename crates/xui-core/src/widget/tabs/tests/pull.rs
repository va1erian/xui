use super::*;
use crate::arrange::{LayoutExt, build, column};
use crate::widget::{Button, Placeable};

/// Two pages whose tabs, once pulled out, send 100 and their index.
fn two(ui: &Ui<usize>) -> Tabs<usize> {
    Tabs::new(ui, Rect::new(0, 0, 200, 120))
        .unwrap()
        .page("One", &[])
        .page("Two", &[])
        .on_change(Some)
        .on_pull(|index| Some(100 + index))
}

/// Presses at `from`, moves to `to` and lets go, in the strip's coordinates.
fn drag(backend: &HeadlessBackend, ui: &Ui<usize>, strip: WidgetId, from: i32, to: (i32, i32)) {
    let (modifiers, button) = (Modifiers::NONE, MouseButton::Left);
    let (x, y) = to;
    let events = [
        Event::MouseDown {
            x: from,
            y: 8,
            button,
            modifiers,
        },
        Event::MouseMove { x, y, modifiers },
        Event::MouseUp {
            x,
            y,
            button,
            modifiers,
        },
    ];
    for event in events {
        backend.inject(ui.window(), strip, event);
    }
}

#[test]
fn a_tab_let_go_away_from_the_strip_is_pulled_out() {
    let (backend, core, ui) = setup();
    let tabs = two(&ui);
    let log = Rc::new(RefCell::new(Vec::new()));
    let runtime = Runtime::primary(core, TestApp(Rc::clone(&log)));
    runtime.attach(backend.as_ref());
    let strip = tabs.shared.strip_id;
    drag(&backend, &ui, strip, 60, (70, 90));
    runtime.drain();
    assert_eq!(*log.borrow(), [101]);
    assert_eq!(tabs.selected(), 0, "it was not selected on the way");
    assert_eq!(tabs.page_count(), 2, "the page is the app's to remove");
    assert_eq!(backend.captured(), None);

    // Near the strip it is an ordinary click.
    drag(&backend, &ui, strip, 60, (62, 36));
    runtime.drain();
    assert_eq!(*log.borrow(), [101, 1]);
}

#[test]
fn a_lost_capture_ends_the_drag() {
    let (backend, core, ui) = setup();
    let tabs = two(&ui);
    let log = Rc::new(RefCell::new(Vec::new()));
    let runtime = Runtime::primary(core, TestApp(Rc::clone(&log)));
    runtime.attach(backend.as_ref());
    let strip = tabs.shared.strip_id;
    let modifiers = Modifiers::NONE;
    let button = MouseButton::Left;
    let at = |y| Event::MouseMove {
        x: 10,
        y,
        modifiers,
    };
    let down = Event::MouseDown {
        x: 10,
        y: 8,
        button,
        modifiers,
    };
    for event in [down, at(90), Event::CaptureChanged] {
        backend.inject(ui.window(), strip, event);
    }
    assert_eq!(tabs.shared.pull.leaving(), None);
}

/// A button that counts itself while it lives.
struct Counted(Button<usize>, #[allow(dead_code)] Rc<()>);

impl Placeable<usize> for Counted {
    fn id(&self) -> WidgetId {
        self.0.id()
    }
}

#[test]
fn a_removed_page_drops_the_widgets_of_its_layout() {
    let (_backend, _core, ui) = setup();
    let tabs = two(&ui);
    let alive = Rc::new(());
    let counted = Rc::clone(&alive);
    let content = column().child(
        build(move |ui: &Ui<usize>| Ok(Counted(Button::new(ui, Rect::default(), "x")?, counted)))
            .fill(1),
    );
    tabs.add_layout_page("Three", content).unwrap();
    assert_eq!(Rc::strong_count(&alive), 2);
    assert_eq!(tabs.remove_page(2), Some(Vec::new()));
    assert_eq!(Rc::strong_count(&alive), 1);
}
