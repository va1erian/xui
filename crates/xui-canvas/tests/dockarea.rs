//! Dragging a [`DockArea`]'s panels with the pointer, on a backend with real
//! hit-testing, capture, stacking and pixels.

use std::cell::RefCell;
use std::rc::Rc;

use xui_canvas::snapshot::{Snapshot, Stage, render_with};
use xui_core::app::{App, Ui};
use xui_core::backend::{Event, WidgetId};
use xui_core::message::Modifiers;
use xui_core::prelude::*;
use xui_core::widget::Dialog;
use xui_core::{Image, Point, Rect};

const SIZE: (i32, i32) = (600, 400);

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Rearranged,
    Pressed(&'static str),
}

/// What the tests look at from outside the app.
#[derive(Clone, Default)]
struct Window {
    dock: Handle<DockArea<Msg>>,
    center: Handle<Panel<Msg>>,
    buttons: [Handle<Button<Msg>>; 3],
    log: Rc<RefCell<Vec<Msg>>>,
}

impl App for Window {
    type Msg = Msg;

    fn update(&mut self, msg: Msg, _ui: &mut Ui<Msg>) {
        self.log.borrow_mut().push(msg);
    }
}

impl Window {
    /// One panel at the left and two at the right, each with a button.
    fn layout(&self) -> Layout<Msg> {
        let content = |name: &'static str, handle: &Handle<Button<Msg>>| {
            column()
                .padding(8)
                .child(button(name).on_click(Msg::Pressed(name)).bind(handle))
        };
        let [tools, colors, layers] = &self.buttons;
        let middle = column().padding(8).child(label("The middle"));
        let middle = panel(middle).bind(&self.center);
        let area = dock_area(column().child(middle.fill(1)))
            .panel(dock_panel("tools", "Tools", content("tools", tools)).size(120, 160))
            .panel(
                dock_panel("colors", "Colors", content("colors", colors))
                    .side(DockSide::Right)
                    .size(140, 120),
            )
            .panel(
                dock_panel("layers", "Layers", content("layers", layers))
                    .side(DockSide::Right)
                    .size(140, 160),
            )
            .on_change(Msg::Rearranged)
            .bind(&self.dock);
        column().child(area.fill(1))
    }

    /// The panels at `side`, in order.
    fn docked(&self, side: DockSide) -> Vec<String> {
        let state = self.dock.get().state();
        let here = state.panels.into_iter();
        here.filter(|panel| panel.open && !panel.floating && panel.side == side)
            .map(|panel| panel.key)
            .collect()
    }

    /// Where button `at` is in the window.
    fn button(&self, stage: &Stage<'_, Msg>, at: usize) -> Rect {
        stage.ui().window_bounds(self.buttons[at].get().id())
    }

    fn take_log(&self) -> Vec<Msg> {
        self.log.take()
    }
}

/// Runs `step` on the window and captures what it leaves.
fn run(step: impl FnOnce(&Stage<'_, Msg>, &Window) + 'static) -> Image {
    let window = Window::default();
    let app = window.clone();
    let size = Snapshot::new(Dip(SIZE.0 as f32), Dip(SIZE.1 as f32));
    render_with(
        size,
        move |ui| {
            ui.root(app.layout())?;
            Ok(app)
        },
        move |stage| step(stage, &window),
    )
    .expect("the window renders")
}

fn press(stage: &Stage<'_, Msg>, (x, y): (i32, i32)) {
    stage.inject(Event::MouseDown {
        x,
        y,
        button: MouseButton::Left,
        modifiers: Modifiers::NONE,
    });
}

fn release(stage: &Stage<'_, Msg>, (x, y): (i32, i32)) {
    stage.inject(Event::MouseUp {
        x,
        y,
        button: MouseButton::Left,
        modifiers: Modifiers::NONE,
    });
}

/// Presses at `from` and moves to `to` in steps, as a hand does.
fn drag(stage: &Stage<'_, Msg>, from: (i32, i32), to: (i32, i32)) {
    press(stage, from);
    for step in 1..=8 {
        let at = |a: i32, b: i32| a + (b - a) * step / 8;
        stage.hover(at(from.0, to.0), at(from.1, to.1));
    }
}

fn click(stage: &Stage<'_, Msg>, rect: Rect) {
    stage.click((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2);
}

/// A point on the caption of the panel whose content holds `button`.
fn caption(button: Rect) -> (i32, i32) {
    (button.left + 20, button.top - 20)
}

#[test]
fn a_panel_dragged_off_its_side_floats_and_goes_on_working() {
    let image = run(|stage, window| {
        let from = window.button(stage, 0);
        drag(stage, caption(from), (caption(from).0 + 200, 150));
        release(stage, (caption(from).0 + 200, 150));
        let to = window.button(stage, 0);
        assert_eq!(to.left, from.left + 200 + 4, "it keeps to the pointer");
        assert!(window.docked(DockSide::Left).is_empty());
        assert_eq!(window.take_log(), [Msg::Rearranged]);

        click(stage, to);
        assert_eq!(window.take_log(), [Msg::Pressed("tools")]);
    });
    let (border, inside) = (image.pixel(200, 200), image.pixel(210, 200));
    assert_ne!(border, inside, "a floating panel is outlined");
}

#[test]
fn a_panel_docks_between_two_others_where_the_preview_shows() {
    let during = run(|stage, window| {
        let from = caption(window.button(stage, 0));
        drag(stage, from, (530, 190));
        assert!(window.take_log().is_empty(), "nothing is settled yet");
    });
    let after = run(|stage, window| {
        let from = caption(window.button(stage, 0));
        drag(stage, from, (530, 190));
        release(stage, (530, 190));
        assert_eq!(
            window.docked(DockSide::Right),
            ["colors", "tools", "layers"]
        );
        assert_eq!(window.take_log(), [Msg::Rearranged]);
        click(stage, window.button(stage, 0));
        assert_eq!(window.take_log(), [Msg::Pressed("tools")]);
    });
    assert_ne!(during.pixel(462, 200), after.pixel(462, 200));
}

#[test]
fn pressing_inside_a_covered_panel_brings_it_to_the_front() {
    run(|stage, window| {
        let dock = window.dock.get();
        dock.float("tools", [Dip(200.0), Dip(100.0), Dip(140.0), Dip(120.0)]);
        dock.float("colors", [Dip(260.0), Dip(100.0), Dip(140.0), Dip(120.0)]);
        let (tools, colors) = (window.button(stage, 0), window.button(stage, 1));
        let shared = (colors.left + 4, (colors.top + colors.bottom) / 2);
        assert!(
            tools.contains(Point::new(shared.0, shared.1)),
            "the buttons overlap"
        );

        stage.click(shared.0, shared.1);
        assert_eq!(window.take_log(), [Msg::Pressed("colors")]);
        stage.click(tools.left + 4, shared.1);
        stage.click(shared.0, shared.1);
        let tools = Msg::Pressed("tools");
        assert_eq!(window.take_log(), [tools.clone(), tools]);
    });
}

#[test]
fn a_drag_is_not_lost_when_the_pointer_outruns_the_panel() {
    run(|stage, window| {
        let from = caption(window.button(stage, 0));
        press(stage, from);
        stage.hover(from.0 + 300, from.1 + 200);
        stage.hover(from.0 + 300, 9_000);
        stage.hover(300, 200);
        release(stage, (300, 200));
        let tools = window.button(stage, 0);
        // The caption is still held 20 px above the button, inside a border of 4.
        assert_eq!((tools.left + 20 - 4, tools.top - 20 - 4), (300, 200));
        // Let go, it stays where it is.
        stage.hover(20, 20);
        assert_eq!(window.button(stage, 0), tools);
    });
}

#[test]
fn the_dividers_and_a_floating_border_resize_what_they_bound() {
    run(|stage, window| {
        let width = window.button(stage, 0).width();
        drag(stage, (122, 200), (162, 200));
        release(stage, (162, 200));
        assert_eq!(window.button(stage, 0).width(), width + 40);

        let layers = window.button(stage, 2).top;
        drag(stage, (530, 200), (530, 250));
        release(stage, (530, 250));
        assert_eq!(window.button(stage, 2).top, layers + 50);

        let dock = window.dock.get();
        dock.float("tools", [Dip(200.0), Dip(100.0), Dip(140.0), Dip(120.0)]);
        let width = window.button(stage, 0).width();
        drag(stage, (338, 160), (368, 160));
        release(stage, (368, 160));
        assert_eq!(window.button(stage, 0).width(), width + 30);
        assert_eq!(window.take_log(), vec![Msg::Rearranged; 3]);
    });
}

#[test]
fn a_docked_panel_never_covers_one_that_floats() {
    run(|stage, window| {
        let dock = window.dock.get();
        dock.float("tools", [Dip(440.0), Dip(0.0), Dip(140.0), Dip(120.0)]);
        // Under the floating panel.
        dock.dock("colors", DockSide::Right, 0);
        click(stage, window.button(stage, 0));
        assert_eq!(window.take_log(), [Msg::Pressed("tools")]);
    });
}

#[test]
fn a_node_is_found_in_the_window_however_deep_it_is() {
    run(|stage, window| {
        let ui = stage.ui();
        let button = window.buttons[2].get().id();
        assert_ne!(ui.bounds(button), ui.window_bounds(button));
        assert_eq!(ui.window_bounds(button).right, SIZE.0 - 8);
        assert_eq!(ui.window_bounds(WidgetId::NONE), Rect::default());
    });
}

#[test]
fn a_panel_docked_by_a_double_click_goes_under_the_ones_that_float() {
    run(|stage, window| {
        let dock = window.dock.get();
        dock.float("colors", [Dip(4.0), Dip(20.0), Dip(140.0), Dip(120.0)]);
        dock.float("tools", [Dip(250.0), Dip(200.0), Dip(120.0), Dip(120.0)]);
        let (x, y) = caption(window.button(stage, 0));
        stage.inject(Event::MouseDoubleClick {
            x,
            y,
            button: MouseButton::Left,
            modifiers: Modifiers::NONE,
        });
        release(stage, (x, y));
        assert_eq!(window.docked(DockSide::Left), ["tools"]);
        assert_eq!(window.take_log(), [Msg::Rearranged]);
        click(stage, window.button(stage, 1));
        assert_eq!(window.take_log(), [Msg::Pressed("colors")]);
    });
}

#[test]
fn a_panel_dropped_back_where_it_was_is_not_a_change() {
    run(|stage, window| {
        let before = window.dock.get().state();
        let from = caption(window.button(stage, 1));
        drag(stage, from, (300, 200));
        stage.hover(from.0, from.1);
        release(stage, from);
        assert_eq!(window.dock.get().state(), before);
        assert!(window.take_log().is_empty());
    });
}

#[test]
fn a_change_the_app_makes_leaves_an_open_dialog_on_top() {
    for closed in ["layers", "colors"] {
        run(move |stage, window| {
            let dock = window.dock.get();
            dock.float("tools", [Dip(230.0), Dip(130.0), Dip(140.0), Dip(140.0)]);
            dock.float("colors", [Dip(10.0), Dip(10.0), Dip(140.0), Dip(100.0)]);
            let button = window.button(stage, 0);
            let dialog = Dialog::confirm(stage.ui(), "Title", "Message").expect("a dialog");
            dialog.open();
            dock.set_open(closed, false);
            dock.set_open("layers", true);
            click(stage, button);
            assert!(!window.take_log().contains(&Msg::Pressed("tools")));
        });
    }
}

#[test]
fn content_created_later_goes_under_the_panels_that_float() {
    run(|stage, window| {
        let dock = window.dock.get();
        dock.float("tools", [Dip(200.0), Dip(100.0), Dip(140.0), Dip(120.0)]);
        let page = Handle::<Panel<Msg>>::new();
        let center = column().child(panel(column()).bind(&page).fill(1));
        window.center.get().set_layout(center).expect("a page");
        let document = button("Document").on_click(Msg::Pressed("document"));
        let document = column().child(document.fill(1));
        page.get().set_layout(document).expect("a document");
        stage.emit(Msg::Rearranged);
        window.take_log();

        click(stage, window.button(stage, 0));
        stage.click(300, 350);
        let pressed = ["tools", "document"].map(Msg::Pressed);
        assert_eq!(window.take_log(), pressed);
    });
}

#[test]
fn an_area_inside_another_stays_under_the_panels_that_float_outside_it() {
    run(|stage, window| {
        let inner = Handle::<DockArea<Msg>>::new();
        let float = |key: &'static str, x: f32| {
            let press = button(key).on_click(Msg::Pressed(key)).fill(1);
            dock_panel(key, key, column().child(press))
                .floating(x, 60.0)
                .size(160, 200)
        };
        let area = dock_area(column())
            .panel(float("behind", 100.0))
            .panel(float("front", 160.0))
            .bind(&inner);
        let center = column().child(area.fill(1));
        window.center.get().set_layout(center).expect("an area");
        let dock = window.dock.get();
        dock.float("tools", [Dip(180.0), Dip(100.0), Dip(140.0), Dip(120.0)]);
        stage.emit(Msg::Rearranged);
        window.take_log();
        let tools = window.button(stage, 0);

        // The inner panel behind the other one comes up, but no further.
        stage.click(130, 200);
        click(stage, tools);
        assert_eq!(window.take_log(), ["behind", "tools"].map(Msg::Pressed));
        inner.get().set_open("front", true);
        stage.emit(Msg::Rearranged);
        window.take_log();
        click(stage, tools);
        assert_eq!(window.take_log(), [Msg::Pressed("tools")]);
    });
}
