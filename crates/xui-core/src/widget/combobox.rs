#![forbid(unsafe_code)]

//! [`ComboBox`]: a drop-down list. A field shows the selected item; a popup
//! below it, hidden until clicked or opened with Space or Return, lists the
//! choices. While open the list holds the keyboard focus, and a press anywhere
//! else closes it.
//!
//! A list too long for the window opens on the side of the field with more
//! room, shows as many whole rows as fit there and scrolls with the wheel and
//! the arrows. A container that clips its children can still cut it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::control::{Control, HasText};
use crate::app::Ui;
use crate::backend::{NodeKind, NodeSpec, Result, WidgetId};
use crate::geometry::Rect;
use crate::icon::IconRef;
use crate::property::{Properties, Property, Value, node};
use crate::units::Dip;
use crate::widget::popup::Unroll;

type SelectMapper<M> = RefCell<Option<Box<dyn Fn(usize) -> Option<M>>>>;

const TEXT_SIZE: Dip = Dip(12.0);
const ROW: Dip = Dip(24.0);
const PADDING: Dip = Dip(4.0);
const ARROW: Dip = Dip(8.0);
/// The design side of an item's leading icon.
const ICON: Dip = Dip(16.0);
/// The design gap between an item's icon and its text.
const ICON_GAP: Dip = Dip(6.0);

/// State the field and popup painters and event mappers share.
struct Shared<M: 'static> {
    items: Vec<String>,
    /// One optional leading icon per item, parallel to `items`.
    icons: RefCell<Vec<Option<IconRef>>>,
    selected: Cell<usize>,
    open: Cell<bool>,
    /// The list opening and closing.
    unroll: Rc<Unroll>,
    hover: Cell<Option<usize>>,
    /// The rows the list shows.
    list: List,
    enabled: Cell<bool>,
    on_select: SelectMapper<M>,
}

/// A drop-down list of choices.
pub struct ComboBox<M: 'static> {
    field: Control<M>,
    popup: Control<M>,
    shared: Rc<Shared<M>>,
}

mod behavior;
mod list;

use behavior::{field_event, paint_field, paint_popup, popup_event, set_open};
use list::List;

impl<M: 'static> ComboBox<M> {
    /// Creates a combo box over `items` at `bounds`, the first item selected.
    pub(crate) fn new(ui: &Ui<M>, bounds: Rect, items: &[&str]) -> Result<ComboBox<M>> {
        let shared = Rc::new(Shared {
            items: items.iter().map(|i| i.to_string()).collect(),
            icons: RefCell::new(vec![None; items.len()]),
            selected: Cell::new(0),
            open: Cell::new(false),
            unroll: Unroll::new(),
            hover: Cell::new(None),
            list: List::new(items.len()),
            enabled: Cell::new(true),
            on_select: RefCell::new(None),
        });
        let first = shared.items.first().cloned().unwrap_or_default();
        let spec = NodeSpec::new(NodeKind::ComboBox, bounds).text(first);
        let field = Control::new(ui, &spec.tab_stop())?;
        // Below the field until it opens, which places it for good.
        let height = ROW.to_px(ui.dpi()).value() * items.len() as i32;
        let rect = Rect::new(
            bounds.left,
            bounds.bottom,
            bounds.right,
            bounds.bottom + height,
        );
        // The open list holds the focus, so it takes Tab itself, to close.
        let mut spec = NodeSpec::new(NodeKind::Custom, rect).popup().wants_tab();
        spec.visible = false;
        let popup = Control::new(ui, &spec)?;
        let (field_id, popup_id) = (field.id(), popup.id());
        // A menu opened over the list gives the focus back to the field.
        ui.set_focus_home(popup_id, Some(field_id));
        {
            let s = Rc::clone(&shared);
            let theme = ui.theme_handle();
            let flag = field.selected_handle();
            field.set_painter(Rc::new(move |c| {
                paint_field(&s, c, theme.get(), flag.get())
            }));
        }
        {
            let s = Rc::clone(&shared);
            let ui = ui.clone();
            field.on_events(move |e| field_event(&s, &ui, field_id, popup_id, e));
        }
        {
            let s = Rc::clone(&shared);
            let theme = ui.theme_handle();
            popup.set_painter(Rc::new(move |c| paint_popup(&s, c, theme.get())));
        }
        {
            let s = Rc::clone(&shared);
            let ui = ui.clone();
            popup.on_events(move |e| popup_event(&s, &ui, field_id, popup_id, e));
        }
        Ok(ComboBox {
            field,
            popup,
            shared,
        })
    }

    /// Maps a chosen row to the app's message: the closure receives the index
    /// and returns `Some(msg)` to raise it, or `None` to ignore it.
    ///
    /// It is raised by a click on a row and by every Up or Down that moves the
    /// selection, with the list open or closed. So Return and Escape only close
    /// the list: Escape does not undo an arrow choice.
    /// [`select`](ComboBox::select) raises nothing.
    pub fn on_select(self, mapper: impl Fn(usize) -> Option<M> + 'static) -> ComboBox<M> {
        *self.shared.on_select.borrow_mut() = Some(Box::new(mapper));
        self
    }

    /// Gives item `index` a leading icon, shown before its text in the dropdown
    /// list and, while it is selected, in the closed box. An index past the end
    /// is ignored; items without an icon keep their layout.
    pub fn item_icon(self, index: usize, icon: impl Into<IconRef>) -> ComboBox<M> {
        self.set_item_icon(index, Some(icon.into()));
        self
    }

    /// Sets or clears (`None`) item `index`'s leading icon at runtime.
    pub fn set_item_icon(&self, index: usize, icon: Option<IconRef>) {
        if let Some(slot) = self.shared.icons.borrow_mut().get_mut(index) {
            *slot = icon;
            self.field.invalidate();
            self.popup.invalidate();
        }
    }

    /// Item `index`'s leading icon, if it has one.
    pub fn icon(&self, index: usize) -> Option<IconRef> {
        self.shared.icons.borrow().get(index).copied().flatten()
    }

    /// The selected index.
    pub fn selected(&self) -> usize {
        self.shared.selected.get()
    }

    /// Whether the list is open. In `on_select`, an open list means the choice
    /// came from the keyboard: a row click closes it before it raises.
    pub fn is_open(&self) -> bool {
        self.shared.open.get()
    }

    /// Selects `index` programmatically, updating the field text without
    /// raising the select event.
    pub fn select(&self, index: usize) {
        if let Some(item) = self.shared.items.get(index) {
            self.shared.selected.set(index);
            self.shared.list.reveal(index);
            self.field.set_text(item);
            self.field.invalidate();
            self.popup.invalidate();
        }
    }

    /// The field's node identity.
    pub fn id(&self) -> WidgetId {
        self.field.id()
    }

    /// Enables or disables the combo box. A disabled box is dimmed, closes its
    /// list and ignores input.
    pub fn set_enabled(&self, enabled: bool) {
        if !enabled {
            let ids = (self.field.id(), self.popup.id());
            set_open(self.field.ui(), ids, &self.shared, false);
        }
        self.shared.enabled.set(enabled);
        for c in [&self.field, &self.popup] {
            c.set_enabled(enabled);
            c.invalidate();
        }
    }

    /// Marks the field selected, so its painter draws an outline (a form
    /// editor's selection).
    pub fn set_selected(&self, selected: bool) {
        self.field.set_selected(selected);
    }
}

impl<M: 'static> HasText for ComboBox<M> {
    /// The selected item's text.
    fn text(&self) -> String {
        match self.shared.items.get(self.shared.selected.get()) {
            Some(item) => item.clone(),
            None => String::new(),
        }
    }

    /// Selects the item equal to `text`; a no-op if no item matches.
    fn set_text(&self, text: &str) {
        if let Some(index) = self.shared.items.iter().position(|item| item == text) {
            self.select(index);
        }
    }
}

impl<M: 'static> Properties for ComboBox<M> {
    fn properties(&self) -> Vec<Property> {
        vec![
            Property {
                name: "selected",
                value: Value::Integer(self.selected() as i64),
            },
            node::enabled(self.field.ui(), self.id()),
            node::visible(self.field.ui(), self.id()),
        ]
    }

    fn set_property(&self, name: &str, value: Value) -> bool {
        let ui = self.field.ui();
        if node::set_visible(ui, self.id(), name, &value) {
            // A hidden box closes its list, which is a node of its own.
            set_open(ui, (self.id(), self.popup.id()), &self.shared, false);
            return true;
        }
        match (name, value) {
            ("selected", Value::Integer(index)) if index >= 0 => {
                self.select(index as usize);
                true
            }
            ("enabled", Value::Bool(enabled)) => {
                self.set_enabled(enabled);
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests;
