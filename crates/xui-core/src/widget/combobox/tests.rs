#![forbid(unsafe_code)]

//! Headless tests for [`ComboBox`](super::ComboBox).

use super::*;
use crate::app::{App, Core, Runtime};
use crate::backend::headless::HeadlessBackend;
use crate::backend::{Backend, Event, PlatformSpec};
use crate::message::{Key, Modifiers, MouseButton};

struct TestApp(Rc<RefCell<Vec<u32>>>);

impl App for TestApp {
    type Msg = u32;
    fn update(&mut self, msg: u32, _ui: &mut Ui<u32>) {
        self.0.borrow_mut().push(msg);
    }
}

fn setup() -> (Rc<HeadlessBackend>, Rc<Core<u32>>, Ui<u32>) {
    let backend = Rc::new(HeadlessBackend::new());
    let window = backend.open_window(&PlatformSpec::new("test")).unwrap();
    let core = Core::new(backend.clone(), window);
    let ui = Ui::new(Rc::clone(&core));
    (backend, core, ui)
}

fn down(x: i32, y: i32) -> Event {
    Event::MouseDown {
        x,
        y,
        button: MouseButton::Left,
        modifiers: Modifiers::NONE,
    }
}

/// Where a list of `count` rows goes under a box at the window's top left.
fn below(ui: &Ui<u32>, count: i32) -> Rect {
    let row = ROW.to_px(ui.dpi()).value();
    Rect::new(0, 28, 120, 28 + row * count)
}

fn visible(backend: &HeadlessBackend, id: WidgetId) -> bool {
    backend.node(id).expect("node").3
}

#[test]
fn choosing_a_row_updates_and_raises_a_message() {
    let (backend, core, ui) = setup();
    let combo = ComboBox::new(&ui, Rect::new(0, 0, 120, 28), &["one", "two", "three"])
        .unwrap()
        .on_select(|i| Some(i as u32));
    let log = Rc::new(RefCell::new(Vec::new()));
    let rt = Runtime::primary(core, TestApp(Rc::clone(&log)));
    rt.deliver(combo.id(), &down(5, 5));
    let popup = combo.popup.id();
    assert!(visible(&backend, popup));
    // Events carry node-local coordinates, as the backend decodes them.
    let row = ROW.to_px(ui.dpi()).value().max(1);
    rt.deliver(popup, &down(5, row * 2 + row / 2));
    rt.deliver(WidgetId::NONE, &Event::Wake);
    assert_eq!(combo.selected(), 2);
    assert_eq!(combo.text(), "three");
    assert_eq!(*log.borrow(), vec![2]);
}

#[test]
fn hiding_an_open_box_closes_its_list() {
    let (backend, core, ui) = setup();
    let combo = ComboBox::new(&ui, Rect::new(0, 0, 120, 28), &["one", "two"]).unwrap();
    let rt = Runtime::primary(core, TestApp(Rc::default()));
    rt.deliver(combo.id(), &down(5, 5));
    assert!(visible(&backend, combo.popup.id()));
    assert!(combo.set_property("visible", Value::Bool(false)));
    assert!(!visible(&backend, combo.id()));
    assert!(!visible(&backend, combo.popup.id()));
    assert!(!combo.shared.open.get());
}

use crate::backend::headless::DrawOp;
use crate::icon::Lucide;

fn text_rect(ops: &[DrawOp], needle: &str) -> Option<Rect> {
    ops.iter().find_map(|op| match op {
        DrawOp::Text(rect, text, _) if text == needle => Some(*rect),
        _ => None,
    })
}

fn strokes(ops: &[DrawOp]) -> usize {
    ops.iter()
        .filter(|op| {
            matches!(
                op,
                DrawOp::LineStroked(..) | DrawOp::StrokeEllipseStroked(..)
            )
        })
        .count()
}

#[test]
fn an_item_icon_shifts_only_its_own_text_in_the_list_and_the_field() {
    let (backend, _core, ui) = setup();
    let combo = ComboBox::new(&ui, Rect::new(0, 0, 160, 28), &["one", "two"])
        .unwrap()
        .item_icon(1, Lucide::Info);
    assert_eq!(combo.icon(0), None);
    assert_eq!(combo.icon(1), Some(IconRef::Lucide(Lucide::Info)));
    assert_eq!(combo.icon(9), None, "an index past the end has no icon");

    // The list: `two` carries an icon, `one` keeps the 4 px inset.
    backend.render(combo.popup.id());
    let ops = backend.ops(combo.popup.id());
    assert_eq!(text_rect(&ops, "one").expect("row").left, 4);
    // 4 inset + 16 icon + 6 gap at 96 dpi.
    assert_eq!(text_rect(&ops, "two").expect("row").left, 26);
    assert!(strokes(&ops) > 0, "the icon painted strokes: {ops:?}");

    // The closed field shows the selected item's icon, if any.
    backend.render(combo.id());
    let plain = backend.ops(combo.id());
    assert_eq!(text_rect(&plain, "one").expect("text").left, 4);
    assert_eq!(strokes(&plain), 0, "item 0 has no icon");
    combo.select(1);
    backend.render(combo.id());
    let iconed = backend.ops(combo.id());
    assert_eq!(text_rect(&iconed, "two").expect("text").left, 26);
    assert!(strokes(&iconed) > 0);

    combo.set_item_icon(1, None);
    assert_eq!(combo.icon(1), None);
    backend.render(combo.id());
    assert_eq!(text_rect(&backend.ops(combo.id()), "two").unwrap().left, 4);
}

#[test]
fn a_combo_without_icons_draws_no_icon_strokes() {
    let (backend, _core, ui) = setup();
    let combo = ComboBox::new(&ui, Rect::new(0, 0, 160, 28), &["one", "two"]).unwrap();
    backend.render(combo.popup.id());
    assert_eq!(strokes(&backend.ops(combo.popup.id())), 0);
}

#[test]
fn escape_closes_the_popup() {
    let (backend, core, ui) = setup();
    let combo = ComboBox::new(&ui, Rect::new(0, 0, 120, 28), &["one", "two"]).unwrap();
    let rt = Runtime::primary(core, TestApp(Rc::new(RefCell::new(Vec::new()))));
    let popup = combo.popup.id();
    assert!(!visible(&backend, popup), "the popup starts hidden");
    rt.deliver(combo.id(), &down(5, 5));
    assert!(visible(&backend, popup), "a click opens the popup");
    rt.deliver(
        combo.id(),
        &Event::KeyDown {
            key: Key::ESCAPE,
            modifiers: Modifiers::NONE,
            repeat: 1,
            system: false,
        },
    );
    assert!(!visible(&backend, popup), "Escape closes the popup");
}

fn frame(backend: &HeadlessBackend, rt: &Rc<Runtime<TestApp>>, ms: u64) {
    backend.advance(std::time::Duration::from_millis(ms));
    rt.deliver(WidgetId::NONE, &Event::Frame);
}

fn popup_bounds(backend: &HeadlessBackend, combo: &ComboBox<u32>) -> Rect {
    backend.node(combo.popup.id()).expect("node").1
}

#[test]
fn the_list_unrolls_open_and_rolls_shut() {
    let (backend, core, ui) = setup();
    backend.set_now(std::time::Duration::ZERO);
    let combo = ComboBox::new(&ui, Rect::new(0, 0, 120, 28), &["one", "two", "three"])
        .unwrap()
        .on_select(|i| Some(i as u32));
    let log = Rc::new(RefCell::new(Vec::new()));
    let rt = Runtime::primary(core, TestApp(Rc::clone(&log)));
    let popup = combo.popup.id();
    let full = below(&ui, 3);

    rt.deliver(combo.id(), &down(5, 5));
    let start = popup_bounds(&backend, &combo);
    assert!(visible(&backend, popup));
    assert_eq!((start.left, start.top), (full.left, full.top));
    assert!(start.height() < full.height());
    frame(&backend, &rt, 20);
    let part = popup_bounds(&backend, &combo);
    assert!(part.height() > start.height() && part.height() < full.height());
    frame(&backend, &rt, 500);
    assert_eq!(popup_bounds(&backend, &combo), full);
    let requests = backend.frame_requests();
    frame(&backend, &rt, 500);
    assert_eq!(backend.frame_requests(), requests);

    // A pick closes it, but the message is not held back.
    let row = ROW.to_px(ui.dpi()).value().max(1);
    rt.deliver(popup, &down(5, row + row / 2));
    rt.deliver(WidgetId::NONE, &Event::Wake);
    assert_eq!(*log.borrow(), vec![1]);
    assert!(visible(&backend, popup), "still rolling shut");
    frame(&backend, &rt, 20);
    assert!(popup_bounds(&backend, &combo).height() < full.height());
    rt.deliver(popup, &down(5, row / 2));
    rt.deliver(WidgetId::NONE, &Event::Wake);
    assert_eq!(*log.borrow(), vec![1], "a list rolling shut takes no input");
    frame(&backend, &rt, 500);
    assert!(!visible(&backend, popup));

    // Reopened while rolling shut, it ends open.
    rt.deliver(combo.id(), &down(5, 5));
    rt.deliver(combo.id(), &down(5, 5));
    frame(&backend, &rt, 20);
    rt.deliver(combo.id(), &down(5, 5));
    frame(&backend, &rt, 500);
    assert!(visible(&backend, popup));
    assert_eq!(popup_bounds(&backend, &combo), full);
}

#[test]
fn without_a_clock_the_list_opens_and_closes_at_once() {
    let (backend, core, ui) = setup();
    let combo = ComboBox::new(&ui, Rect::new(0, 0, 120, 28), &["one", "two"]).unwrap();
    let rt = Runtime::primary(core, TestApp(Rc::default()));
    rt.deliver(combo.id(), &down(5, 5));
    assert_eq!(popup_bounds(&backend, &combo), below(&ui, 2));
    assert!(visible(&backend, combo.popup.id()));
    rt.deliver(combo.id(), &down(5, 5));
    assert!(!visible(&backend, combo.popup.id()));
    assert_eq!(backend.frame_requests(), 0);
}

fn key(key: Key) -> Event {
    Event::KeyDown {
        key,
        modifiers: Modifiers::NONE,
        repeat: 1,
        system: false,
    }
}

type Log = Rc<RefCell<Vec<u32>>>;

/// A three-item box whose log records every `on_select` message.
fn mapped() -> (
    Rc<HeadlessBackend>,
    Rc<Runtime<TestApp>>,
    ComboBox<u32>,
    Log,
) {
    let (backend, core, ui) = setup();
    let combo = ComboBox::new(&ui, Rect::new(0, 0, 120, 28), &["one", "two", "three"])
        .unwrap()
        .on_select(|i| Some(i as u32));
    let log = Log::default();
    let rt = Runtime::primary(core, TestApp(Rc::clone(&log)));
    (backend, rt, combo, log)
}

fn send(rt: &Rc<Runtime<TestApp>>, id: WidgetId, event: &Event) {
    rt.deliver(id, event);
    rt.deliver(WidgetId::NONE, &Event::Wake);
}

fn node_text(backend: &HeadlessBackend, id: WidgetId) -> String {
    backend.node(id).expect("node").2
}

#[test]
fn an_arrow_in_the_open_list_raises_once_and_return_adds_nothing() {
    let (backend, rt, combo, log) = mapped();
    send(&rt, combo.id(), &down(5, 5));
    send(&rt, combo.id(), &key(Key::DOWN));
    assert_eq!(*log.borrow(), vec![1]);
    send(&rt, combo.id(), &key(Key::RETURN));
    assert!(!visible(&backend, combo.popup.id()));
    assert_eq!(*log.borrow(), vec![1]);
}

#[test]
fn arrows_on_the_closed_box_raise_each_change_only() {
    let (backend, rt, combo, log) = mapped();
    send(&rt, combo.id(), &key(Key::UP));
    assert!(log.borrow().is_empty(), "already at the first item");
    for k in [Key::DOWN, Key::DOWN, Key::DOWN] {
        send(&rt, combo.id(), &key(k));
    }
    assert_eq!(*log.borrow(), vec![1, 2], "the last item stays put");
    send(&rt, combo.id(), &key(Key::UP));
    assert_eq!(*log.borrow(), vec![1, 2, 1]);
    assert_eq!(combo.selected(), 1);
    assert!(!visible(&backend, combo.popup.id()));
}

#[test]
fn a_keyboard_choice_updates_the_field_text() {
    let (backend, rt, combo, _log) = mapped();
    send(&rt, combo.id(), &key(Key::DOWN));
    assert_eq!(node_text(&backend, combo.id()), "two");
}

#[test]
fn a_clicked_row_updates_the_field_text() {
    let (backend, rt, combo, _log) = mapped();
    send(&rt, combo.id(), &down(5, 5));
    let row = ROW.to_px(96).value().max(1);
    send(&rt, combo.popup.id(), &down(5, row * 2 + row / 2));
    assert_eq!(node_text(&backend, combo.id()), "three");
}

#[test]
fn selecting_from_code_raises_nothing() {
    let (backend, rt, combo, log) = mapped();
    combo.select(2);
    rt.deliver(WidgetId::NONE, &Event::Wake);
    assert!(log.borrow().is_empty());
    assert_eq!(node_text(&backend, combo.id()), "three");
}

#[test]
fn an_empty_box_does_not_open() {
    let (backend, core, ui) = setup();
    let combo = ComboBox::<u32>::new(&ui, Rect::new(0, 0, 120, 28), &[]).unwrap();
    let rt = Runtime::primary(core, TestApp(Rc::default()));
    rt.deliver(combo.id(), &down(5, 5));
    assert!(!combo.is_open());
    assert!(!visible(&backend, combo.popup.id()));
}

#[test]
fn one_row_is_highlighted_under_the_pointer_or_else_the_selected_one() {
    let (backend, core, ui) = setup();
    let combo =
        ComboBox::<u32>::new(&ui, Rect::new(0, 0, 120, 28), &["one", "two", "three"]).unwrap();
    let rt = Runtime::primary(core, TestApp(Rc::default()));
    rt.deliver(combo.id(), &down(5, 5));
    let (popup, row) = (combo.popup.id(), ROW.to_px(ui.dpi()).value());
    let accent = ui.theme_handle().get().accent;
    let highlighted = || {
        backend.render(popup);
        let rows = backend.ops(popup).into_iter().filter_map(|op| match op {
            DrawOp::Fill(rect, color) if color == accent => Some((rect.top - 28) / row),
            _ => None,
        });
        rows.collect::<Vec<_>>()
    };
    assert_eq!(highlighted(), [0]);
    let hover = Event::MouseMove {
        x: 5,
        y: row * 2 + 1,
        modifiers: Modifiers::NONE,
    };
    rt.deliver(popup, &hover);
    assert_eq!(highlighted(), [2]);
    rt.deliver(popup, &Event::MouseLeave);
    assert_eq!(highlighted(), [0]);
}
