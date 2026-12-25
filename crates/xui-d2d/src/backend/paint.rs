#![forbid(unsafe_code)]

//! Painting a window, or a detached node's pane: the theme background, then
//! every visible node's painter in creation order, each clipped to its reach
//! and to what Windows says needs repainting.

use std::rc::Rc;

use xui_core::Theme;
use xui_core::backend::{Painter, WidgetId, WindowId};
use xui_core::geometry::Rect;

use super::Shared;
use super::canvas::D2dCanvas;
use super::pane::Change;
use super::scene::intersect;
use crate::sys::gfx::{Frame, RectF, Target};
use crate::sys::window;

/// How far a painter's pixels may reach outside its node, in design units:
/// strokes are centred on an edge and focus rings and glows go further. The
/// software backend uses the same margin, so a widget draws the same on both.
const OVERDRAW_DIP: i32 = 8;

/// One node to paint in a frame.
struct Draw {
    painter: Painter,
    bounds: Rect,
    reach: Rect,
}

/// What a frame is drawn on.
struct View {
    target: Rc<Target>,
    /// Whether the target was just created and so holds no picture yet.
    fresh: bool,
    size: (i32, i32),
    dpi: u32,
    theme: Theme,
}

impl Shared {
    /// Repaints a node's whole area, and the margin its painter may overdraw;
    /// nothing for a hidden node.
    pub(super) fn invalidate(&self, id: WidgetId) {
        let area = self.scene.borrow().shown_area(id);
        if let Some(area) = area {
            self.invalidate_area(id, area);
        }
    }

    /// [`invalidate`](Self::invalidate) for `id` and everything inside it,
    /// which may reach beyond it.
    pub(super) fn invalidate_subtree(&self, id: WidgetId) {
        let members = self.scene.borrow().subtree(id);
        for member in members {
            self.invalidate(member);
        }
    }

    /// Repaints `area` (window coordinates) and the overdraw margin around it,
    /// in the window that shows `id`.
    pub(super) fn invalidate_area(&self, id: WidgetId, area: Rect) {
        let (Some(window), Some(hwnd)) = (self.window_of(id), self.hwnd_showing(id)) else {
            return;
        };
        let margin = OVERDRAW_DIP * self.dpi_of(window) as i32 / 96;
        let host = self.scene.borrow().host_of(id);
        let (left, top) = self.origin_of(host);
        window::invalidate(hwnd, Some(grow(area, margin).offset(-left, -top)));
    }

    /// Repaints what a change to `id` and what is in it left stale; `None`
    /// when nothing changed.
    pub(super) fn repaint_change(&self, id: WidgetId, areas: Option<Vec<Rect>>) {
        let changed = areas.is_some();
        self.repaint_areas(id, areas);
        if changed
            && let Some(window) = self.window_of(id)
            && self.has_panes(window)
        {
            // What is detached inside `id` is shown elsewhere.
            self.invalidate_subtree(id);
            self.sync_panes(window, Change::Moved(&[]));
        }
    }

    /// Repaints what a change to `id` alone left stale; `None` when nothing
    /// changed.
    pub(super) fn repaint_areas(&self, id: WidgetId, areas: Option<Vec<Rect>>) {
        let (Some(areas), Some(window)) = (areas, self.window_of(id)) else {
            return;
        };
        for area in areas {
            self.invalidate_area(id, area);
        }
        self.place_surfaces(window);
    }

    pub(super) fn invalidate_window(&self, window: WindowId) {
        if let Some(hwnd) = self.hwnd_of(window) {
            window::invalidate(hwnd, None);
        }
        for pane in self.panes.borrow().values() {
            if pane.window == window {
                window::invalidate(pane.hwnd, None);
            }
        }
    }

    /// What to draw `window` on, or the pane of its node `host`. The target is
    /// created on first use.
    fn view_of(&self, window: WindowId, host: Option<WidgetId>) -> Option<View> {
        let (mut windows, mut panes) = (self.windows.borrow_mut(), self.panes.borrow_mut());
        let state = windows.get_mut(&window.raw())?;
        let (dpi, theme) = (state.dpi, state.theme);
        let (target, hwnd, size) = match host {
            Some(host) => {
                let pane = panes.get_mut(&host)?;
                (&mut pane.target, pane.hwnd, window::client_size(pane.hwnd))
            }
            None => (&mut state.target, state.hwnd, state.size),
        };
        let fresh = target.is_none();
        if fresh {
            *target = Target::new(hwnd, size.0, size.1).map(Rc::new);
        }
        Some(View {
            target: target.clone()?,
            fresh,
            size,
            dpi,
            theme,
        })
    }

    /// The nodes that `window`, or the pane of its node `host`, paints inside
    /// `dirty` (window coordinates), in paint order.
    fn plan(&self, window: WindowId, host: Option<WidgetId>, dirty: Rect, dpi: u32) -> Vec<Draw> {
        let margin = OVERDRAW_DIP * dpi as i32 / 96;
        let scene = self.scene.borrow();
        scene
            .iter()
            .filter(|(_, node)| node.window == window)
            .filter_map(|(id, node)| {
                let painter = node.painter.clone()?;
                if !scene.effectively_visible(id) || scene.host_of(id) != host {
                    return None;
                }
                let bounds = scene.absolute_bounds(id)?;
                let grown = if node.contained {
                    bounds
                } else {
                    grow(bounds, margin)
                };
                let mut reach = intersect(grown, dirty);
                if let Some(clip) = scene.ancestor_clip(id) {
                    reach = intersect(reach, clip);
                }
                (!reach.is_empty()).then_some(Draw {
                    painter,
                    bounds,
                    reach,
                })
            })
            .collect()
    }

    /// Handles `WM_PAINT` for `window`.
    pub(super) fn paint(&self, window: WindowId) {
        let Some(hwnd) = self.hwnd_of(window) else {
            return;
        };
        window::paint(hwnd, |dirty| self.paint_dirty(window, None, dirty));
    }

    /// Paints `dirty` (client pixels) of `window`, or of the pane of its node
    /// `host`.
    pub(super) fn paint_dirty(&self, window: WindowId, host: Option<WidgetId>, dirty: Rect) {
        let Some(View {
            target,
            fresh,
            size,
            dpi,
            theme,
        }) = self.view_of(window, host)
        else {
            return;
        };
        let bounds = Rect::new(0, 0, size.0, size.1);
        // A new target must be painted whole, not only where Windows asks.
        let dirty = if fresh {
            bounds
        } else {
            intersect(dirty, bounds)
        };
        if dirty.is_empty() {
            return;
        }
        let (left, top) = self.origin_of(host);
        let draws = self.plan(window, host, dirty.offset(left, top), dpi);

        target.begin();
        target.push_clip(RectF::from(dirty));
        {
            let mut canvas = D2dCanvas::new(Rc::clone(&target), bounds, dpi, false);
            xui_core::theme::look::paint_background(&mut canvas, dirty, bounds, &theme);
        }
        for draw in &draws {
            let at = draw.bounds.offset(-left, -top);
            target.set_origin(0.0, 0.0);
            target.push_clip(RectF::from(draw.reach.offset(-left, -top)));
            target.set_origin(at.left as f32, at.top as f32);
            let local = Rect::new(0, 0, at.width(), at.height());
            let mut canvas = D2dCanvas::new(Rc::clone(&target), local, dpi, true);
            (draw.painter)(&mut canvas);
            drop(canvas);
            target.set_origin(0.0, 0.0);
            target.pop_clip();
        }
        target.set_origin(0.0, 0.0);
        target.pop_clip();
        let frame = target.end();
        if frame != Frame::Presented {
            self.drop_target(window, host);
        }
        // Only a lost device is repainted at once: any other error could repeat
        // for ever, so it waits for the next repaint something else asks for.
        if frame == Frame::Lost {
            self.invalidate_window(window);
        }
    }

    /// Drops the target of `window`, or of the pane of its node `host`; the
    /// next paint makes another.
    pub(super) fn drop_target(&self, window: WindowId, host: Option<WidgetId>) {
        match host {
            Some(host) => {
                if let Some(pane) = self.panes.borrow_mut().get_mut(&host) {
                    pane.target = None;
                }
            }
            None => {
                if let Some(state) = self.windows.borrow_mut().get_mut(&window.raw()) {
                    state.target = None;
                }
            }
        }
    }
}

/// `rect` with `margin` more on every side.
fn grow(rect: Rect, margin: i32) -> Rect {
    Rect::new(
        rect.left - margin,
        rect.top - margin,
        rect.right + margin,
        rect.bottom + margin,
    )
}
