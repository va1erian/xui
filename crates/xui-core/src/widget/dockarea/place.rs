#![forbid(unsafe_code)]

//! [`DockArea`] in a layout, and its property surface.

use super::DockArea;
use super::state::DockSide;
use crate::app::Ui;
use crate::backend::WidgetId;
use crate::geometry::{Rect, Size};
use crate::layout::Constraints;
use crate::property::{Properties, Property, PropertyInfo, Value, node};
use crate::widget::Placeable;

impl<M: 'static> Placeable<M> for DockArea<M> {
    fn id(&self) -> WidgetId {
        DockArea::id(self)
    }

    /// What the content in the middle wants, with the sides in use around it.
    fn measure(&self, ui: &Ui<M>, constraints: Constraints) -> Size {
        let s = &self.shared;
        let center = s
            .center
            .measure(ui, Constraints::unbounded(constraints.dpi));
        let state = s.state.borrow();
        // The area's present size must not matter here, or it would feed back.
        let [left, right, top, bottom] = s.with_space(|space| {
            DockSide::ALL.map(|side| space.reach_up_to(&state, side, i32::MAX))
        });
        Size::new(
            center.width.saturating_add(left).saturating_add(right),
            center.height.saturating_add(top).saturating_add(bottom),
        )
    }

    fn placed(&self, _ui: &Ui<M>, _rect: Rect) {
        self.shared.relayout(true);
        self.shared.restack();
    }
}

impl<M: 'static> Properties for DockArea<M> {
    fn properties(&self) -> Vec<Property> {
        vec![
            node::enabled(self.control.ui(), self.id()),
            node::visible(self.control.ui(), self.id()),
        ]
    }

    fn set_property(&self, name: &str, value: Value) -> bool {
        if node::set_visible(self.control.ui(), self.id(), name, &value) {
            return true;
        }
        match (name, value) {
            ("enabled", Value::Bool(enabled)) => {
                self.set_enabled(enabled);
                true
            }
            _ => false,
        }
    }

    fn schema(&self) -> Vec<PropertyInfo> {
        vec![node::ENABLED, node::VISIBLE]
    }
}
