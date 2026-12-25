#![forbid(unsafe_code)]

//! [`Ui::popup_area`](crate::app::Ui::popup_area): where a node's popup can show.

use std::rc::Rc;

use super::setup;
use crate::backend::headless::HeadlessBackend;
use crate::backend::{Backend, NodeKind, NodeSpec, ParentRef, WidgetId};
use crate::geometry::Rect;

fn create(backend: &Rc<HeadlessBackend>, parent: ParentRef, bounds: Rect) -> WidgetId {
    let spec = NodeSpec::new(NodeKind::Container, bounds);
    backend.create(parent, &spec).unwrap()
}

#[test]
fn the_popup_area_of_an_ordinary_node_is_the_client_area() {
    let (backend, window, _core, ui) = setup();
    let outer = create(
        &backend,
        ParentRef::Window(window),
        Rect::new(10, 20, 210, 220),
    );
    let inner = create(&backend, ParentRef::Widget(outer), Rect::new(5, 5, 50, 30));
    backend.resize_window(window, 800, 600);
    assert_eq!(ui.popup_area(inner), Rect::new(0, 0, 800, 600));
}

#[test]
fn the_popup_area_inside_a_detached_node_is_that_nodes_window_bounds() {
    let (backend, window, _core, ui) = setup();
    backend.allow_detaching();
    let outer = create(
        &backend,
        ParentRef::Window(window),
        Rect::new(10, 20, 210, 220),
    );
    let frame = create(
        &backend,
        ParentRef::Widget(outer),
        Rect::new(900, -60, 1100, 180),
    );
    let inner = create(&backend, ParentRef::Widget(frame), Rect::new(5, 5, 50, 30));
    assert!(ui.set_detached(frame, true));
    let shown = Rect::new(910, -40, 1110, 200);
    assert_eq!(ui.popup_area(inner), shown);
    assert_eq!(ui.popup_area(frame), shown);
}
