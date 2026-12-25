#![forbid(unsafe_code)]

//! Which OS window shows a node: the one of the nearest detached node it is
//! in, or its top-level window's.

use xui_core::backend::WidgetId;
use xui_core::geometry::Rect;

use super::Scene;

impl Scene {
    /// The detached node whose window shows `id`: `id` itself or the nearest
    /// one it is in. `None` for a node its top-level window shows.
    pub(in crate::backend) fn host_of(&self, id: WidgetId) -> Option<WidgetId> {
        let mut current = Some(id);
        while let Some(id) = current {
            let node = self.get(id)?;
            if node.detached {
                return Some(id);
            }
            current = node.parent.widget();
        }
        None
    }

    /// Sorts `ids` by paint order, bottom first. A node comes after the ones it
    /// is in.
    pub(in crate::backend) fn sort_by_paint_order(&self, ids: &mut [WidgetId]) {
        ids.sort_unstable_by_key(|id| self.get(*id).map(|node| node.seq));
    }

    /// The area where a dialog keeps input from the detached node `host`: all
    /// of the window's `client` area, or of a node both are in, which is what
    /// an app embedded there has. `host` would be under the dialog's scrim
    /// (`NodeSpec::modal`) if it were not detached.
    pub(in crate::backend) fn blocker(&self, host: WidgetId, client: Rect) -> Option<Rect> {
        let node = self.get(host)?;
        let mut above = self.order.range(node.seq + 1..).map(|(_, id)| *id);
        above.find_map(|id| {
            let other = self.get(id)?;
            // A dialog being built has no size yet.
            if !other.modal
                || other.bounds.is_empty()
                || other.window != node.window
                || !self.all_ancestry(id, |n| n.visible && n.enabled)
            {
                return None;
            }
            match other.parent.widget() {
                Some(parent) if parent == host || !self.is_ancestor(parent, host) => None,
                Some(parent) => self.absolute_bounds(parent),
                None => Some(client),
            }
        })
    }

    /// Whether `id` can be reached in the window that shows it.
    pub(super) fn is_open_to_input(&self, id: WidgetId, client: Rect) -> bool {
        self.host_of(id)
            .is_none_or(|host| self.blocker(host, client).is_none())
    }
}

#[cfg(test)]
mod tests {
    use xui_core::backend::{ParentRef, WindowId};

    use super::super::Node;
    use super::*;

    const CLIENT: Rect = Rect::new(0, 0, 400, 300);

    fn id(raw: u64) -> WidgetId {
        WidgetId::from_raw(raw)
    }

    fn window() -> WindowId {
        WindowId::from_raw(1)
    }

    /// A clipped area (1) that fills the window, a detached node in it (2)
    /// partly outside, and a node inside that one (3).
    fn scene() -> Scene {
        let mut scene = Scene::default();
        let mut area = Node::new(window(), ParentRef::Window(window()), CLIENT);
        area.clip = Some(CLIENT);
        scene.insert(id(1), area);
        let mut palette = Node::new(
            window(),
            ParentRef::Widget(id(1)),
            Rect::new(-50, 100, 50, 200),
        );
        palette.detached = true;
        scene.insert(id(2), palette);
        let inside = Rect::new(10, 10, 60, 60);
        scene.insert(id(3), Node::new(window(), ParentRef::Widget(id(2)), inside));
        scene
    }

    #[test]
    fn a_node_is_shown_by_the_nearest_detached_one_it_is_in() {
        let scene = scene();
        assert_eq!(scene.host_of(id(1)), None);
        assert_eq!(scene.host_of(id(2)), Some(id(2)));
        assert_eq!(scene.host_of(id(3)), Some(id(2)));
    }

    #[test]
    fn each_window_is_hit_only_by_what_it_shows() {
        let scene = scene();
        let pane = Some(id(2));
        assert_eq!(
            scene.hit_test(window(), pane, -35, 115),
            Some((id(3), 5, 5))
        );
        assert_eq!(scene.hit_test(window(), pane, 200, 200), None);
        // The main window has its own content where the palette lies over it.
        assert_eq!(
            scene.hit_test(window(), None, 20, 150),
            Some((id(1), 20, 150))
        );
        assert_eq!(scene.hit_test(window(), None, -35, 115), None);
    }

    #[test]
    fn a_detached_node_leaves_the_clips_around_it() {
        let scene = scene();
        assert_eq!(scene.ancestor_clip(id(2)), None);
        assert_eq!(scene.ancestor_clip(id(3)), None);
    }

    /// A node that is modal, which may not have grown with its parent yet.
    fn scrim(parent: ParentRef) -> Node {
        let mut node = Node::new(window(), parent, Rect::new(0, 0, 100, 100));
        node.modal = true;
        node
    }

    #[test]
    fn a_dialog_blocks_what_was_detached_under_it() {
        let mut scene = scene();
        let cover = Node::new(window(), ParentRef::Window(window()), CLIENT);
        scene.insert(id(4), cover);
        assert_eq!(scene.blocker(id(2), CLIENT), None, "no dialog");
        scene.insert(id(5), scrim(ParentRef::Window(window())));
        assert_eq!(scene.blocker(id(2), CLIENT), Some(CLIENT));
        scene.get_mut(id(5)).unwrap().visible = false;
        assert_eq!(scene.blocker(id(2), CLIENT), None, "a closed one");
        scene.get_mut(id(5)).unwrap().visible = true;
        let size = std::mem::take(&mut scene.get_mut(id(5)).unwrap().bounds);
        assert_eq!(scene.blocker(id(2), CLIENT), None, "one being built");
        scene.get_mut(id(5)).unwrap().bounds = size;
        scene.raise(id(2));
        assert_eq!(scene.blocker(id(2), CLIENT), None, "raised over it");
    }

    #[test]
    fn a_dialog_of_an_embedded_app_blocks_only_what_that_app_detached() {
        let mut scene = scene();
        let whole = Rect::new(50, 20, 250, 170);
        let root = Node::new(window(), ParentRef::Window(window()), whole);
        scene.insert(id(4), root);
        let inside = Rect::new(0, 30, 200, 150);
        let mut palette = Node::new(window(), ParentRef::Widget(id(4)), inside);
        palette.detached = true;
        scene.insert(id(5), palette);
        scene.insert(id(6), scrim(ParentRef::Widget(id(4))));
        assert_eq!(scene.blocker(id(5), CLIENT), Some(whole));
        assert_eq!(scene.blocker(id(2), CLIENT), None);
    }
}
