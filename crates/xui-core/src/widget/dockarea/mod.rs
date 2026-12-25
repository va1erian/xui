#![forbid(unsafe_code)]

//! [`DockArea`]: panels docked at the sides of some content, which the user
//! drags to another side, floats over the content, resizes and closes.
//!
//! A floating panel stays inside the area, or, when the area is detachable, is
//! shown in an OS window of its own. Either way it is a node of the area's
//! window, so its widgets keep their state and their messages wherever the
//! panel goes.
//!
//! [`state`] is what the user arranges, [`geometry`] turns it into rectangles
//! and [`shared`] puts the nodes there. [`caption`] and [`resize`] map the
//! pointer and the keyboard to changes of the state.

mod caption;
mod geometry;
mod place;
mod resize;
mod shared;
mod state;
#[cfg(test)]
mod tests;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use self::shared::{PanelNodes, Shared};
pub use self::state::{DockLength, DockPanelState, DockSide, DockState};
use super::control::Control;
use crate::app::Ui;
use crate::arrange::Layout;
use crate::backend::{BackendError, Event, NodeKind, NodeSpec, Result, WidgetId};
use crate::geometry::Rect;
use crate::theme::look::backdrop;
use crate::units::Dip;
use crate::widget::Panel;

/// Content with panels docked at its sides or floating over it.
///
/// Built with [`dock_area`](crate::arrange::dock_area). The user drags a panel
/// by its caption: near a side it docks there, elsewhere it floats, and
/// holding Ctrl keeps it afloat. A double click on the caption (or Enter)
/// switches between the two, Esc gives up a drag, and the caption's button
/// closes the panel, which the app opens again with
/// [`set_open`](DockArea::set_open). In a
/// [detachable](DockArea::set_detachable) area a floating panel is a window of
/// its own: it can be dragged out of the area's window, and it docks when it is
/// dragged back near a side.
///
/// The methods here change the arrangement without raising the area's message.
pub struct DockArea<M: 'static> {
    control: Control<M>,
    /// The nodes of the dividers, the preview and the panels. They go before
    /// `shared`, which their painters and event mappers hold.
    nodes: RefCell<Vec<Control<M>>>,
    /// The arrangement the panels were created with.
    initial: RefCell<DockState>,
    shared: Rc<Shared<M>>,
}

/// A node of the area with nothing in it yet.
fn node<M: 'static>(ui: &Ui<M>) -> Result<Control<M>> {
    Control::new(ui, &NodeSpec::new(NodeKind::Container, Rect::default()))
}

impl<M: 'static> DockArea<M> {
    /// An area at `bounds` around `center`, without panels.
    pub(crate) fn new(ui: &Ui<M>, bounds: Rect, center: Layout<M>) -> Result<DockArea<M>> {
        let control = Control::new(ui, &NodeSpec::new(NodeKind::Container, bounds))?;
        let theme = ui.theme_handle();
        control.set_painter(Rc::new(move |canvas| {
            backdrop(canvas, theme.get().background);
        }));

        let scoped = ui.with_parent(control.id());
        let middle = Panel::plain(&scoped, Rect::default())?;
        middle.set_layout(center)?;
        let edges = [
            node(&scoped)?,
            node(&scoped)?,
            node(&scoped)?,
            node(&scoped)?,
        ];
        let preview = node(&scoped)?;
        preview.set_visible(false);
        let theme = ui.theme_handle();
        preview.set_painter(Rc::new(move |canvas| {
            caption::paint_preview(canvas, theme.get());
        }));

        let shared = Rc::new(Shared {
            id: control.id(),
            ui: scoped,
            center: middle,
            panels: RefCell::default(),
            edges: [0, 1, 2, 3].map(|at: usize| edges[at].id()),
            preview: preview.id(),
            state: RefCell::default(),
            placed: RefCell::default(),
            stacking: RefCell::default(),
            raised: RefCell::default(),
            drag: RefCell::default(),
            before: RefCell::default(),
            hover_close: Cell::new(None),
            focused: Cell::new(None),
            focus_home: Cell::new(None),
            on_change: RefCell::default(),
            detachable: Cell::new(false),
        });
        for (side, edge) in DockSide::ALL.into_iter().zip(&edges) {
            divider(&shared, edge, side.stacks_down());
            listen(&shared, edge, move |s, event| {
                resize::edge_event(s, side, event)
            });
        }
        let s = Rc::clone(&shared);
        shared.ui.watch_creations(shared.id, move || s.covered());
        let mut nodes = Vec::from(edges);
        nodes.push(preview);
        Ok(DockArea {
            control,
            nodes: RefCell::new(nodes),
            initial: RefCell::default(),
            shared,
        })
    }

    /// Adds the panel `state` describes, showing `title` over `content`.
    pub(crate) fn add_panel(
        &self,
        state: DockPanelState,
        title: String,
        content: Layout<M>,
    ) -> Result<()> {
        let s = &self.shared;
        if s.state.borrow().position(&state.key).is_some() {
            let twice = format!("two dock panels have the key {:?}", state.key);
            return Err(BackendError::Other(twice));
        }
        let index = s.panels.borrow().len();
        let frame = node(&s.ui)?;
        let inside = s.ui.with_parent(frame.id());
        let spec = NodeSpec::new(NodeKind::Container, Rect::default()).tab_stop();
        let caption = Control::new(&inside, &spec)?;
        let body = Panel::plain(&inside, Rect::default())?;
        body.set_layout(content)?;
        let gap = node(&s.ui)?;
        s.panels.borrow_mut().push(PanelNodes {
            key: state.key.clone(),
            frame: frame.id(),
            caption: caption.id(),
            gap: gap.id(),
            content: body,
        });
        s.stacking.borrow_mut().push(index);
        s.state.borrow_mut().panels.push(state);
        self.initial.replace(s.state.borrow().clone());
        self.connect(index, &title, [&frame, &caption, &gap]);
        self.nodes.borrow_mut().extend([frame, caption, gap]);
        s.relayout(true);
        s.restack();
        Ok(())
    }

    /// Gives the nodes of panel `index` their painters and event mappers.
    fn connect(&self, index: usize, title: &str, [frame, caption, gap]: [&Control<M>; 3]) {
        let theme = self.shared.ui.theme_handle();
        {
            let (s, theme) = (Rc::clone(&self.shared), Rc::clone(&theme));
            frame.set_painter(Rc::new(move |canvas| {
                resize::paint_frame(canvas, s.floats(index), theme.get());
            }));
        }
        listen(&self.shared, frame, move |s, event| {
            resize::frame_event(s, index, event)
        });
        let s = Rc::clone(&self.shared);
        self.shared
            .ui
            .watch_presses(frame.id(), move || s.pressed(index));

        let (s, title) = (Rc::clone(&self.shared), title.to_owned());
        caption.set_painter(Rc::new(move |canvas| {
            caption::paint(&s, index, &title, canvas, theme.get());
        }));
        listen(&self.shared, caption, move |s, event| {
            caption::event(s, index, event)
        });

        divider(&self.shared, gap, false);
        listen(&self.shared, gap, move |s, event| {
            resize::gap_event(s, index, event)
        });
    }

    /// Maps a change the user made to the arrangement to the app's message.
    pub fn on_change(self, f: impl Fn() -> Option<M> + 'static) -> DockArea<M> {
        self.shared.on_change.replace(Some(Box::new(f)));
        self
    }

    /// Gives the keyboard to `widget` whenever the user has finished with the
    /// mouse on a caption, a divider or a border. Without a home it stays on
    /// what was pressed. Tab reaches the captions either way.
    pub fn set_focus_home(&self, widget: WidgetId) {
        self.shared.focus_home.set(Some(widget));
    }

    /// Makes the floating panels windows of their own (`true`), which the user
    /// can drag out of the area's window and back in, or keeps them inside the
    /// area (`false`, the default).
    ///
    /// It needs a backend with such windows, which the Direct2D one is. On any
    /// other the panels keep floating inside the area.
    pub fn set_detachable(&self, detachable: bool) {
        self.shared.detachable.set(detachable);
        self.shared.relayout(false);
    }

    /// Whether the panel `key` is shown in a window of its own now; `false`
    /// for an unknown key.
    pub fn is_detached(&self, key: &str) -> bool {
        let panels = self.shared.panels.borrow();
        let detached = |frame| self.is_open(key) && self.shared.ui.is_detached(frame);
        panels
            .iter()
            .any(|panel| panel.key == key && detached(panel.frame))
    }

    /// The area's node identity.
    pub fn id(&self) -> WidgetId {
        self.control.id()
    }

    /// The handle widgets built inside this area parent to.
    pub fn ui(&self) -> &Ui<M> {
        &self.shared.ui
    }

    /// Shows or hides the area with everything in it.
    pub fn set_visible(&self, visible: bool) {
        self.control.set_visible(visible);
    }

    /// Enables or disables the area with everything in it.
    pub fn set_enabled(&self, enabled: bool) {
        self.control.set_enabled(enabled);
    }

    /// Whether the panel `key` is open; `false` for an unknown key.
    pub fn is_open(&self, key: &str) -> bool {
        let state = self.shared.state.borrow();
        state.position(key).is_some_and(|at| state.panels[at].open)
    }

    /// Opens the panel `key` where it was, or closes it. An unknown key does
    /// nothing.
    pub fn set_open(&self, key: &str, open: bool) {
        self.change(|state| {
            if let Some(at) = state.position(key) {
                state.panels[at].open = open;
            }
        });
        if open {
            self.bring_to_front(key);
        }
    }

    /// Opens the panel `key` docked at `side`, before the panel that is
    /// `index`-th there (last when there are fewer). An unknown key does
    /// nothing.
    pub fn dock(&self, key: &str, side: DockSide, index: usize) {
        self.change(|state| {
            if let Some(at) = state.position(key) {
                self.shared.dock(state, at, side, index);
            }
        });
    }

    /// Opens the panel `key` floating over the others at `[x, y, width,
    /// height]`, from the area's top-left corner. An unknown key does nothing.
    pub fn float(&self, key: &str, place: [Dip; 4]) {
        self.change(|state| {
            if let Some(at) = state.position(key) {
                let panel = &mut state.panels[at];
                (panel.open, panel.floating) = (true, true);
                panel.float = place;
            }
        });
        self.bring_to_front(key);
    }

    /// The arrangement, for the app to store.
    pub fn state(&self) -> DockState {
        self.shared.state.borrow().clone()
    }

    /// Goes back to an arrangement [`state`](Self::state) returned, possibly
    /// in an earlier version of the app: panels it does not know keep their
    /// place, and ones that are gone are ignored.
    pub fn restore(&self, saved: &DockState) {
        self.change(|state| state.adopt(saved));
    }

    /// Goes back to the arrangement the area was created with.
    pub fn reset(&self) {
        self.restore(&self.initial.borrow());
    }

    /// Applies `f` to the arrangement, ending a drag in progress first.
    fn change(&self, f: impl FnOnce(&mut DockState)) {
        let s = &self.shared;
        caption::cancel(s);
        f(&mut s.state.borrow_mut());
        s.relayout(false);
        s.restack();
    }

    fn bring_to_front(&self, key: &str) {
        let panels = self.shared.panels.borrow();
        if let Some(panel) = panels.iter().position(|panel| panel.key == key) {
            if self.shared.floats(panel) {
                // The app asks for it, whatever lies over the panels now.
                self.shared.raised.take();
            }
            self.shared.bring_to_front(panel);
        }
    }
}

/// Maps the events of `node`, one of the area's own, with `map`.
fn listen<M: 'static>(
    shared: &Rc<Shared<M>>,
    node: &Control<M>,
    map: impl Fn(&Shared<M>, &Event) -> Option<M> + 'static,
) {
    let s = Rc::clone(shared);
    node.on_events(move |event| {
        let msg = map(&s, event);
        s.give_focus_back(event);
        msg
    });
}

/// Makes `node` look like a divider; `across` when it moves sideways.
fn divider<M: 'static>(s: &Shared<M>, node: &Control<M>, across: bool) {
    let theme = s.ui.theme_handle();
    node.set_painter(Rc::new(move |canvas| {
        resize::paint_divider(canvas, theme.get());
    }));
    node.set_visible(false);
    s.ui.set_cursor(node.id(), resize::divider_cursor(across));
}
