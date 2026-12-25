#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::rc::Rc;

use crate::app::{App, Core, Runtime, Ui};
use crate::arrange::{
    DockPanelBuild, Handle, LayoutExt, Mounted, column, dock_area, dock_panel, label,
};
use crate::backend::headless::HeadlessBackend;
use crate::backend::{Backend, Event, PlatformSpec, WidgetId};
use crate::geometry::{Point, Rect};
use crate::message::{Key, Modifiers, MouseButton};
use crate::widget::{DockArea, DockPanelState};

/// What the area raises when the user changes the arrangement.
pub(super) const CHANGED: u32 = 1;

pub(super) struct TestApp(Rc<RefCell<Vec<u32>>>);

impl App for TestApp {
    type Msg = u32;

    fn update(&mut self, msg: u32, _ui: &mut Ui<u32>) {
        self.0.borrow_mut().push(msg);
    }
}

/// An area filling an 800 by 600 window.
pub(super) struct Fixture {
    pub(super) backend: Rc<HeadlessBackend>,
    pub(super) core: Rc<Core<u32>>,
    pub(super) ui: Ui<u32>,
    pub(super) runtime: Rc<Runtime<TestApp>>,
    pub(super) log: Rc<RefCell<Vec<u32>>>,
    pub(super) area: Rc<DockArea<u32>>,
    pub(super) mounted: Mounted<u32>,
}

/// A panel with a label for its content.
pub(super) fn panel(key: &str) -> DockPanelBuild<u32> {
    dock_panel(key, key, column().child(label(key)))
}

/// Panels "a" and "b", both docked at the left: "a" at y 0..297, the divider
/// at 297..302, "b" below, 200 wide, and the side's divider at x 200..205.
pub(super) fn two_panels() -> Fixture {
    fixture(vec![panel("a"), panel("b")])
}

pub(super) fn fixture(panels: Vec<DockPanelBuild<u32>>) -> Fixture {
    build(panels, Windows::Unasked)
}

/// [`two_panels`] in a detachable area, on a backend with windows for them.
pub(super) fn detachable_panels() -> Fixture {
    build(vec![panel("a"), panel("b")], Windows::Supported)
}

/// [`two_panels`] in a detachable area, on a backend without such windows.
pub(super) fn refused_panels() -> Fixture {
    build(vec![panel("a"), panel("b")], Windows::Missing)
}

/// Whether the area asks for windows of their own, and the backend has them.
#[derive(Clone, Copy, PartialEq)]
enum Windows {
    Unasked,
    Supported,
    Missing,
}

fn build(panels: Vec<DockPanelBuild<u32>>, windows: Windows) -> Fixture {
    let backend = Rc::new(HeadlessBackend::new());
    let window = backend.open_window(&PlatformSpec::new("dock")).unwrap();
    backend.resize_window(window, 800, 600);
    let core = Core::new(backend.clone(), window);
    let ui = Ui::new(Rc::clone(&core));
    let log = Rc::new(RefCell::new(Vec::new()));
    let runtime = Runtime::primary(Rc::clone(&core), TestApp(Rc::clone(&log)));
    runtime.attach(backend.as_ref());
    let handle = Handle::<DockArea<u32>>::new();
    let mut dock = panels
        .into_iter()
        .fold(dock_area(column()), |dock, panel| dock.panel(panel));
    if windows == Windows::Supported {
        backend.allow_detaching();
    }
    if windows != Windows::Unasked {
        dock = dock.detachable();
    }
    let layout = column().child(dock.on_change(CHANGED).bind(&handle).fill(1));
    let mounted = ui.mount(layout).unwrap();
    Fixture {
        backend,
        core,
        ui,
        runtime,
        log,
        area: handle.get(),
        mounted,
    }
}

impl Fixture {
    fn index(&self, key: &str) -> usize {
        let panels = self.area.shared.panels.borrow();
        panels.iter().position(|panel| panel.key == key).unwrap()
    }

    pub(super) fn frame(&self, key: &str) -> WidgetId {
        self.area.shared.panels.borrow()[self.index(key)].frame
    }

    pub(super) fn caption(&self, key: &str) -> WidgetId {
        self.area.shared.panels.borrow()[self.index(key)].caption
    }

    pub(super) fn gap(&self, key: &str) -> WidgetId {
        self.area.shared.panels.borrow()[self.index(key)].gap
    }

    /// Where a node is in the window, which the area fills.
    pub(super) fn bounds(&self, id: WidgetId) -> Rect {
        self.ui.window_bounds(id)
    }

    pub(super) fn visible(&self, id: WidgetId) -> bool {
        self.backend.node(id).unwrap().3
    }

    pub(super) fn panel_state(&self, key: &str) -> DockPanelState {
        let state = self.area.state();
        state.panels.into_iter().find(|p| p.key == key).unwrap()
    }

    pub(super) fn keys(&self) -> Vec<String> {
        self.area
            .state()
            .panels
            .into_iter()
            .map(|p| p.key)
            .collect()
    }

    pub(super) fn messages(&self) -> usize {
        let log = self.log.borrow();
        assert!(log.iter().all(|msg| *msg == CHANGED));
        log.len()
    }

    pub(super) fn send(&self, node: WidgetId, event: Event) {
        self.runtime.deliver(node, &event);
        self.runtime.deliver(WidgetId::NONE, &Event::Wake);
    }

    /// `at`, in the window, as the node's own coordinates are now.
    fn local(&self, node: WidgetId, at: (i32, i32)) -> Point {
        let bounds = self.bounds(node);
        Point::new(at.0 - bounds.left, at.1 - bounds.top)
    }

    pub(super) fn press(&self, node: WidgetId, at: (i32, i32)) {
        let Point { x, y } = self.local(node, at);
        let (button, modifiers) = (MouseButton::Left, Modifiers::NONE);
        self.send(
            node,
            Event::MouseDown {
                x,
                y,
                button,
                modifiers,
            },
        );
    }

    pub(super) fn move_with(&self, node: WidgetId, at: (i32, i32), modifiers: Modifiers) {
        let Point { x, y } = self.local(node, at);
        self.send(node, Event::MouseMove { x, y, modifiers });
    }

    pub(super) fn move_to(&self, node: WidgetId, at: (i32, i32)) {
        self.move_with(node, at, Modifiers::NONE);
    }

    pub(super) fn release(&self, node: WidgetId, at: (i32, i32)) {
        let Point { x, y } = self.local(node, at);
        let (button, modifiers) = (MouseButton::Left, Modifiers::NONE);
        self.send(
            node,
            Event::MouseUp {
                x,
                y,
                button,
                modifiers,
            },
        );
    }

    pub(super) fn drag(&self, node: WidgetId, from: (i32, i32), to: (i32, i32)) {
        self.press(node, from);
        self.move_to(node, to);
        self.release(node, to);
    }

    pub(super) fn double_click(&self, node: WidgetId, at: (i32, i32)) {
        let Point { x, y } = self.local(node, at);
        let (button, modifiers) = (MouseButton::Left, Modifiers::NONE);
        self.send(
            node,
            Event::MouseDoubleClick {
                x,
                y,
                button,
                modifiers,
            },
        );
    }

    pub(super) fn key(&self, node: WidgetId, key: Key) {
        self.send(
            node,
            Event::KeyDown {
                key,
                modifiers: Modifiers::NONE,
                repeat: 1,
                system: false,
            },
        );
    }
}
