#![forbid(unsafe_code)]

//! Tab-order traversal over the scene, with the rules of the software backend.
//!
//! The order is the paint order of the nodes that asked to be tab stops. A stop
//! that another node covers at its centre (the scrim of an open dialog) is not
//! reachable, so the focus cannot leave a modal surface.

use xui_core::backend::{WidgetId, WindowId};
use xui_core::geometry::Rect;

use super::Scene;

impl Scene {
    /// The node Tab (or Shift+Tab when `backwards`) moves the focus to from
    /// `focused` in `window`, wrapping at either end.
    ///
    /// `None` when nothing can take the focus, and when the focus holder keeps
    /// Tab for itself: a node that wants Tab or a popup surface. `client` is
    /// the window's client area.
    pub(in crate::backend) fn tab_destination(
        &self,
        window: WindowId,
        focused: Option<WidgetId>,
        backwards: bool,
        client: Rect,
    ) -> Option<WidgetId> {
        let holder = focused.and_then(|id| self.get(id));
        if holder.is_some_and(|node| node.wants_tab || node.popup) {
            return None;
        }
        let stops: Vec<WidgetId> = self
            .iter()
            .filter(|(id, node)| {
                node.window == window
                    && node.tab_stop
                    && self.effectively_visible(*id)
                    && self.effectively_enabled(*id)
                    && self.is_uncovered(*id)
                    && self.is_open_to_input(*id, client)
            })
            .map(|(id, _)| id)
            .collect();
        let last = stops.len().checked_sub(1)?;
        let position = focused.and_then(|id| stops.iter().position(|stop| *stop == id));
        let index = match (position, backwards) {
            (Some(at), false) => (at + 1) % stops.len(),
            (Some(at), true) => at.checked_sub(1).unwrap_or(last),
            (None, false) => 0,
            (None, true) => last,
        };
        Some(stops[index])
    }

    /// Whether the topmost node at the centre of `id` is `id` or one of its
    /// descendants, i.e. nothing is painted over it.
    fn is_uncovered(&self, id: WidgetId) -> bool {
        let (Some(node), Some(bounds)) = (self.get(id), self.absolute_bounds(id)) else {
            return false;
        };
        let (x, y) = (
            bounds.left + bounds.width() / 2,
            bounds.top + bounds.height() / 2,
        );
        self.hit_test(node.window, self.host_of(id), x, y)
            .is_some_and(|(top, _, _)| top == id || self.is_ancestor(id, top))
    }
}

#[cfg(test)]
mod tests {
    use xui_core::backend::ParentRef;

    use super::super::Node;
    use super::*;

    fn id(raw: u64) -> WidgetId {
        WidgetId::from_raw(raw)
    }

    const WINDOW: u64 = 1;
    const CLIENT: Rect = Rect::new(0, 0, 400, 300);

    fn window() -> WindowId {
        WindowId::from_raw(WINDOW)
    }

    /// Adds node `raw` on its own row, so that no node covers another.
    fn add(scene: &mut Scene, raw: u64, set: impl FnOnce(&mut Node)) {
        let top = raw as i32 * 30;
        let bounds = Rect::new(0, top, 40, top + 20);
        let mut node = Node::new(window(), ParentRef::Window(window()), bounds);
        set(&mut node);
        scene.insert(id(raw), node);
    }

    fn stop(node: &mut Node) {
        node.tab_stop = true;
    }

    fn next(scene: &Scene, from: Option<u64>, backwards: bool) -> Option<WidgetId> {
        scene.tab_destination(window(), from.map(id), backwards, CLIENT)
    }

    #[test]
    fn tab_walks_the_stops_and_wraps() {
        let mut scene = Scene::default();
        add(&mut scene, 1, stop);
        add(&mut scene, 2, |_| {});
        add(&mut scene, 3, |node| {
            stop(node);
            node.visible = false;
        });
        add(&mut scene, 4, stop);
        assert_eq!(next(&scene, None, false), Some(id(1)));
        assert_eq!(next(&scene, None, true), Some(id(4)));
        assert_eq!(next(&scene, Some(1), false), Some(id(4)));
        assert_eq!(next(&scene, Some(4), false), Some(id(1)));
        assert_eq!(next(&scene, Some(1), true), Some(id(4)));
        // A holder that is not a stop continues from the ends.
        assert_eq!(next(&scene, Some(2), false), Some(id(1)));
        assert_eq!(next(&scene, Some(2), true), Some(id(4)));
    }

    #[test]
    fn a_node_that_wants_tab_and_a_popup_keep_it() {
        let mut scene = Scene::default();
        add(&mut scene, 1, |node| {
            stop(node);
            node.wants_tab = true;
        });
        add(&mut scene, 2, |node| node.popup = true);
        add(&mut scene, 3, stop);
        assert_eq!(next(&scene, Some(1), false), None);
        assert_eq!(next(&scene, Some(2), false), None);
        assert_eq!(next(&scene, Some(3), false), Some(id(1)));
    }

    #[test]
    fn disabled_and_covered_stops_are_skipped() {
        let mut scene = Scene::default();
        add(&mut scene, 1, stop);
        add(&mut scene, 2, |node| {
            stop(node);
            node.enabled = false;
        });
        // A disabled container disables the stop inside it.
        add(&mut scene, 3, |node| node.enabled = false);
        let inside = Rect::new(0, 0, 40, 20);
        let mut child = Node::new(window(), ParentRef::Widget(id(3)), inside);
        stop(&mut child);
        scene.insert(id(4), child);
        add(&mut scene, 5, stop);
        // A scrim added later paints over node 5, as an open dialog's does.
        let scrim = Node::new(
            window(),
            ParentRef::Window(window()),
            Rect::new(0, 140, 100, 200),
        );
        scene.insert(id(6), scrim);
        assert_eq!(next(&scene, None, true), Some(id(1)));
        assert_eq!(next(&scene, Some(1), false), Some(id(1)));
    }

    #[test]
    fn a_stop_covered_by_its_own_child_is_still_reachable() {
        let mut scene = Scene::default();
        add(&mut scene, 1, stop);
        let child = Node::new(window(), ParentRef::Widget(id(1)), Rect::new(0, 0, 40, 20));
        scene.insert(id(2), child);
        assert_eq!(next(&scene, None, false), Some(id(1)));
    }

    #[test]
    fn stops_of_another_window_are_not_visited() {
        let mut scene = Scene::default();
        add(&mut scene, 1, stop);
        let other = WindowId::from_raw(2);
        let mut theirs = Node::new(other, ParentRef::Window(other), Rect::new(0, 0, 9, 9));
        stop(&mut theirs);
        scene.insert(id(2), theirs);
        assert_eq!(next(&scene, Some(1), false), Some(id(1)));
    }

    #[test]
    fn no_stops_means_no_destination() {
        let mut scene = Scene::default();
        add(&mut scene, 1, |_| {});
        assert_eq!(next(&scene, None, false), None);
    }
}
