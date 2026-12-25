#![forbid(unsafe_code)]

//! The state a [`DockArea`](super::DockArea)'s nodes share, and the pass that
//! puts them where that state says.

use std::cell::{Cell, RefCell};

use super::geometry::{BORDER, CAPTION, Placed, Space};
use super::resize::divider_cursor;
use super::state::{DockSide, DockState};
use crate::app::Ui;
use crate::backend::{Event, WidgetId};
use crate::geometry::{Point, Rect};
use crate::layout::Constraints;
use crate::message::MouseButton;
use crate::units::{Dip, Px};
use crate::widget::{Panel, Placeable};

/// The nodes of one panel. Panels keep their place in [`Shared::panels`];
/// their order in the state changes as they are docked.
pub(super) struct PanelNodes<M: 'static> {
    pub(super) key: String,
    /// The panel's frame, which holds its caption and content. It stays a
    /// child of the area wherever the panel goes, so docking and floating
    /// only move it.
    pub(super) frame: WidgetId,
    pub(super) caption: WidgetId,
    /// The divider after the panel while it is docked before another one.
    pub(super) gap: WidgetId,
    pub(super) content: Panel<M>,
}

/// Which borders of a floating panel a drag moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Borders {
    pub(super) left: bool,
    pub(super) top: bool,
    pub(super) right: bool,
    pub(super) bottom: bool,
}

/// What the pointer is doing between a press and its release. Points are in
/// the area's coordinates.
pub(super) enum Drag {
    /// Moving a panel by its caption.
    Move {
        /// Where the press was.
        start: Point,
        /// The pressed point of the panel, from its frame's corner: what stays
        /// under the pointer.
        grip: Point,
        /// Whether the pointer has moved far enough to mean it.
        moving: bool,
        /// Where the panel docks if it is let go now.
        target: Option<(DockSide, usize)>,
    },
    /// Holding a caption's close button.
    Close,
    /// Resizing a floating panel by its border.
    Resize {
        start: Point,
        frame: Rect,
        borders: Borders,
    },
    /// Moving the divider between a side and the middle.
    Extent { start: Point, extent: i32 },
    /// Moving the divider between two docked panels.
    Length {
        start: Point,
        /// The side's panels, by their place in the state, and their lengths.
        lengths: Vec<(usize, i32)>,
    },
}

/// Maps a change to the app's message.
type ChangeMapper<M> = Box<dyn Fn() -> Option<M>>;

/// What the area, its nodes' painters and their event mappers share.
pub(super) struct Shared<M: 'static> {
    pub(super) id: WidgetId,
    pub(super) ui: Ui<M>,
    pub(super) center: Panel<M>,
    pub(super) panels: RefCell<Vec<PanelNodes<M>>>,
    pub(super) edges: [WidgetId; 4],
    /// Shows where the panel being moved would dock.
    pub(super) preview: WidgetId,
    pub(super) state: RefCell<DockState>,
    pub(super) placed: RefCell<Placed>,
    /// The panels as they lie over one another while floating, topmost last.
    pub(super) stacking: RefCell<Vec<usize>>,
    /// The panels raised last, which lie over all the others in this order.
    pub(super) raised: RefCell<Vec<usize>>,
    pub(super) drag: RefCell<Option<Drag>>,
    /// The arrangement before that press, which Esc goes back to.
    pub(super) before: RefCell<DockState>,
    /// The panel whose close button is under the pointer.
    pub(super) hover_close: Cell<Option<usize>>,
    /// The panel whose caption has the keyboard.
    pub(super) focused: Cell<Option<usize>>,
    /// The widget that gets the keyboard back after mouse work on the area.
    pub(super) focus_home: Cell<Option<WidgetId>>,
    pub(super) on_change: RefCell<Option<ChangeMapper<M>>>,
    /// Whether floating panels are windows of their own. Cleared when the
    /// backend turns out to have none.
    pub(super) detachable: Cell<bool>,
}

impl<M: 'static> Shared<M> {
    /// The message for what the user did, if it changed the arrangement
    /// `before`. One that looks the same is put back: a divider pressed and
    /// let go has chosen no length.
    pub(super) fn changed(&self, before: &DockState) -> Option<M> {
        if self.looks_like(before) {
            self.state.replace(before.clone());
            self.relayout(false);
            return None;
        }
        self.on_change.borrow().as_ref().and_then(|f| f())
    }

    /// Whether every panel is where `other` puts it.
    fn looks_like(&self, other: &DockState) -> bool {
        let state = self.state.borrow();
        self.with_space(|space| {
            let (now, then) = (space.place(&state), space.place(other));
            state.panels.iter().zip(&now.frames).all(|(panel, frame)| {
                other.position(&panel.key).is_some_and(|at| {
                    let was = &other.panels[at];
                    (panel.open, panel.floating, panel.side) == (was.open, was.floating, was.side)
                        && *frame == then.frames[at]
                })
            })
        })
    }

    /// Gives the keyboard, which the press took, to its home once the button
    /// is up. A hidden or disabled home has no use for it.
    pub(super) fn give_focus_back(&self, event: &Event) {
        let up = matches!(
            event,
            Event::MouseUp {
                button: MouseButton::Left,
                ..
            }
        );
        if let Some(home) = self.focus_home.get()
            && up
            && self.ui.is_reachable(home)
        {
            self.ui.focus(home);
        }
    }

    /// The place in the state of `panel`.
    pub(super) fn at(&self, panel: usize) -> Option<usize> {
        let panels = self.panels.borrow();
        self.state.borrow().position(&panels.get(panel)?.key)
    }

    /// The point `(x, y)` of `node` in the area's coordinates.
    pub(super) fn point(&self, node: WidgetId, x: i32, y: i32) -> Point {
        let node = self.ui.window_bounds(node);
        let area = self.ui.window_bounds(self.id);
        Point::new(node.left - area.left + x, node.top - area.top + y)
    }

    /// Where the frame of `panel` is, unless it is closed.
    pub(super) fn frame(&self, panel: usize) -> Option<Rect> {
        let at = self.at(panel)?;
        self.placed.borrow().frames.get(at).copied().flatten()
    }

    /// Moves floating panel `at` of the state to the corner of `place`.
    pub(super) fn set_float_origin(&self, at: usize, place: Rect) {
        let float = &mut self.state.borrow_mut().panels[at].float;
        float[0] = self.dip(place.left);
        float[1] = self.dip(place.top);
    }

    /// Docks panel `at` of `state`, with the area's present size.
    pub(super) fn dock(&self, state: &mut DockState, at: usize, side: DockSide, index: usize) {
        self.with_space(|space| space.dock(state, at, side, index));
    }

    pub(super) fn dip(&self, px: i32) -> Dip {
        Px(px).to_dip(self.ui.dpi())
    }

    /// Runs `f` with the arithmetic for the area's present size.
    pub(super) fn with_space<R>(&self, f: impl FnOnce(&Space<'_>) -> R) -> R {
        let dpi = self.ui.dpi();
        let panels = self.panels.borrow();
        let natural = |key: &str, width: i32| {
            let panel = panels.iter().find(|panel| panel.key == key);
            panel.map_or(0, |panel| {
                let constraints = Constraints::unbounded(dpi).with_width(width);
                panel.content.measure(&self.ui, constraints).height
            })
        };
        f(&Space {
            size: self.ui.bounds(self.id).size(),
            dpi,
            detached: self.detachable.get(),
            natural: &natural,
        })
    }

    /// Puts every node where the state says. A panel's content is laid out
    /// again when its size changed, or always with `content` (the content may
    /// have).
    pub(super) fn relayout(&self, content: bool) {
        self.arrange(content);
        if !self.detach_floating() {
            self.detachable.set(false);
            self.arrange(content);
        }
    }

    /// Gives every panel that floats a window of its own, if they are to have
    /// one, the topmost last. `false` when the backend cannot.
    fn detach_floating(&self) -> bool {
        if !self.detachable.get() || self.ui.bounds(self.id).is_empty() {
            return true;
        }
        let (panels, stacking) = (self.panels.borrow(), self.stacking.borrow());
        stacking
            .iter()
            .filter(|panel| self.floats(**panel))
            .map(|panel| panels[*panel].frame)
            .all(|frame| self.ui.is_detached(frame) || self.ui.set_detached(frame, true))
    }

    /// The nodes' part of [`relayout`](Self::relayout). A panel gets its window
    /// after it was moved, and loses it before, so neither shows elsewhere.
    fn arrange(&self, content: bool) {
        let panels = self.panels.borrow();
        let state = self.state.borrow().clone();
        for panel in panels.iter() {
            let place = state.position(&panel.key).map(|at| &state.panels[at]);
            let mut detached = self.ui.is_detached(panel.frame);
            if detached && !(self.detachable.get() && place.is_some_and(|place| place.floating)) {
                detached = !self.ui.set_detached(panel.frame, false);
            }
            let open = place.is_some_and(|place| place.open);
            // One that opens in its own window is moved first.
            if !(open && detached) {
                self.ui.set_visible(panel.frame, open);
            }
        }
        if self.ui.bounds(self.id).is_empty() {
            return;
        }
        let placed = self.with_space(|space| space.place(&state));

        let mut moves = vec![(self.center.id(), placed.center)];
        let mut contents = vec![(&self.center, placed.center)];
        for (edge, rect) in self.edges.iter().zip(placed.edges) {
            self.ui.set_visible(*edge, rect.is_some());
            moves.extend(rect.map(|rect| (*edge, rect)));
        }
        for panel in panels.iter() {
            let Some(at) = state.position(&panel.key) else {
                continue;
            };
            self.ui.set_visible(panel.gap, placed.gaps[at].is_some());
            let across = !state.panels[at].side.stacks_down();
            self.ui.set_cursor(panel.gap, divider_cursor(across));
            moves.extend(placed.gaps[at].map(|rect| (panel.gap, rect)));
            if let Some(frame) = placed.frames[at] {
                let (caption, body) = self.inside(frame, state.panels[at].floating);
                moves.push((panel.frame, frame));
                moves.push((panel.caption, caption));
                moves.push((panel.content.id(), body));
                contents.push((&panel.content, body));
            }
        }
        contents
            .retain(|(panel, rect)| content || self.ui.bounds(panel.id()).size() != rect.size());
        moves.retain(|(id, rect)| self.ui.bounds(*id) != *rect);
        self.placed.replace(placed);
        self.ui.apply_moves(&moves);
        for (panel, rect) in contents {
            panel.placed(&self.ui, rect);
        }
        for panel in panels.iter().filter(|p| self.ui.is_detached(p.frame)) {
            let at = state.position(&panel.key);
            let open = at.is_some_and(|at| state.panels[at].open);
            self.ui.set_visible(panel.frame, open);
        }
    }

    /// Notes where `panel`'s window is, after the area's moved without it.
    pub(super) fn window_moved(&self, panel: usize) {
        let frame = self.panels.borrow().get(panel).map(|panel| panel.frame);
        let (Some(frame), Some(at)) = (frame, self.at(panel)) else {
            return;
        };
        let place = self.ui.bounds(frame);
        self.set_float_origin(at, place);
        // A closed panel keeps its window, hidden, but has no frame.
        if let Some(Some(frame)) = self.placed.borrow_mut().frames.get_mut(at) {
            *frame = place;
        }
    }

    /// The caption and the content inside `frame`, in its own coordinates.
    fn inside(&self, frame: Rect, floating: bool) -> (Rect, Rect) {
        let dpi = self.ui.dpi();
        let border = if floating {
            BORDER.to_px(dpi).value()
        } else {
            0
        };
        Rect::from_size(frame.size())
            .shrink(border)
            .split_top(CAPTION.to_px(dpi).value())
    }

    /// Whether `panel` is shown and floats.
    pub(super) fn floats(&self, panel: usize) -> bool {
        let floating = |at: usize| self.state.borrow().panels[at].floating;
        self.is_open(panel) && self.at(panel).is_some_and(floating)
    }

    fn is_open(&self, panel: usize) -> bool {
        let open = |at: usize| self.state.borrow().panels[at].open;
        self.at(panel).is_some_and(open)
    }

    /// Brings `panel` above the other floating ones.
    pub(super) fn bring_to_front(&self, panel: usize) {
        {
            let mut stacking = self.stacking.borrow_mut();
            stacking.retain(|other| *other != panel);
            stacking.push(panel);
        }
        self.restack();
    }

    /// Brings `panel` to the front if it floats under others. One already in
    /// front is left alone, so a popup open over it stays over it.
    pub(super) fn pressed(&self, panel: usize) {
        let front = {
            let stacking = self.stacking.borrow();
            stacking.iter().rev().copied().find(|&at| self.floats(at))
        };
        if self.floats(panel) && front != Some(panel) {
            self.bring_to_front(panel);
        }
    }

    /// Notes that something new lies over the floating panels, which come
    /// back up when the layouts re-flow.
    pub(super) fn covered(&self) {
        self.raised.take();
        self.ui.invalidate_layout();
    }

    /// Raises the floating panels over everything docked, in their order.
    /// Those that are there already stay under a dialog that is open.
    pub(super) fn restack(&self) {
        let mut floating = self.stacking.borrow().clone();
        floating.retain(|panel| self.floats(*panel));
        let mut raised = self.raised.borrow().clone();
        raised.retain(|panel| self.is_open(*panel));
        if raised.ends_with(&floating) {
            return;
        }
        let panels = self.panels.borrow();
        for panel in &floating {
            self.ui.raise(panels[*panel].frame);
        }
        self.raised.replace(floating);
        // They are over everything now, the panels that float in an area
        // around this one included.
        self.ui.tell_covered(self.id);
    }

    /// Ends the drag in progress and gives the pointer back. The drag is gone
    /// before the release, which reports a lost capture at once.
    pub(super) fn end_drag(&self) -> Option<Drag> {
        let drag = self.drag.take();
        if drag.is_some() {
            self.ui.release_capture();
            self.ui.set_visible(self.preview, false);
        }
        drag
    }

    /// Starts `drag` on `node`, which has the pointer until it is let go.
    pub(super) fn start_drag(&self, node: WidgetId, drag: Drag) {
        self.before.replace(self.state.borrow().clone());
        self.drag.replace(Some(drag));
        self.ui.set_capture(node);
    }
}
