#![forbid(unsafe_code)]

//! Changes to a node, and what each leaves to repaint: nothing when the value
//! is the one the node had, or when nothing of it shows before or after.

use xui_core::backend::WidgetId;
use xui_core::geometry::Rect;

use super::{Node, Scene};

impl Scene {
    /// `id`'s bounds in window coordinates, if it shows.
    pub(in crate::backend) fn shown_area(&self, id: WidgetId) -> Option<Rect> {
        self.absolute_bounds(id)
            .filter(|_| self.effectively_visible(id))
    }

    /// Shows or hides `id`; `None` when it already was so, otherwise the areas
    /// to repaint.
    pub(in crate::backend) fn set_visible(
        &mut self,
        id: WidgetId,
        visible: bool,
    ) -> Option<Vec<Rect>> {
        self.change_subtree(id, |node| {
            std::mem::replace(&mut node.visible, visible) != visible
        })
    }

    /// Like [`Scene::set_visible`], for whether `id` takes input.
    pub(in crate::backend) fn set_enabled(
        &mut self,
        id: WidgetId,
        enabled: bool,
    ) -> Option<Vec<Rect>> {
        self.change_subtree(id, |node| {
            std::mem::replace(&mut node.enabled, enabled) != enabled
        })
    }

    /// Like [`Scene::set_visible`], for the clip on `id`'s descendants.
    pub(in crate::backend) fn set_clip(
        &mut self,
        id: WidgetId,
        clip: Option<Rect>,
    ) -> Option<Vec<Rect>> {
        self.change_subtree(id, |node| std::mem::replace(&mut node.clip, clip) != clip)
    }

    /// Like [`Scene::set_visible`], for `id`'s text, which only it paints.
    pub(in crate::backend) fn set_text(&mut self, id: WidgetId, text: &str) -> Option<Vec<Rect>> {
        let node = self.get_mut(id)?;
        if node.text == text {
            return None;
        }
        text.clone_into(&mut node.text);
        Some(self.shown_area(id).into_iter().collect())
    }

    /// Applies `change`, which says whether it changed anything, to `id`, for a
    /// property that also affects what is inside the node.
    fn change_subtree(
        &mut self,
        id: WidgetId,
        change: impl FnOnce(&mut Node) -> bool,
    ) -> Option<Vec<Rect>> {
        let was_shown = self.effectively_visible(id);
        if !change(self.get_mut(id)?) {
            return None;
        }
        if !was_shown && !self.effectively_visible(id) {
            return Some(Vec::new());
        }
        // Children may reach outside their parent, so each one that shows (or
        // showed, when `id` is what was just hidden) is repainted.
        let areas = self
            .subtree(id)
            .into_iter()
            .filter(|member| self.shows_within(*member, id))
            .filter_map(|member| self.absolute_bounds(member))
            .collect();
        Some(areas)
    }

    /// Whether `member` of `root`'s subtree shows when `root` does.
    fn shows_within(&self, member: WidgetId, root: WidgetId) -> bool {
        let mut current = member;
        while current != root {
            let Some(node) = self.get(current) else {
                return false;
            };
            let Some(parent) = node.parent.widget() else {
                return false;
            };
            if !node.visible {
                return false;
            }
            current = parent;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use xui_core::backend::{ParentRef, WindowId};

    use super::*;

    fn id(raw: u64) -> WidgetId {
        WidgetId::from_raw(raw)
    }

    const PARENT: Rect = Rect {
        left: 10,
        top: 10,
        right: 50,
        bottom: 50,
    };
    /// The child's area in the window; it reaches outside its parent.
    const CHILD: Rect = Rect {
        left: 40,
        top: 40,
        right: 90,
        bottom: 90,
    };

    /// A parent (1), its child (2) and a hidden child (3).
    fn scene() -> Scene {
        let window = WindowId::from_raw(1);
        let mut scene = Scene::default();
        scene.insert(id(1), Node::new(window, ParentRef::Window(window), PARENT));
        let at = Rect::new(30, 30, 80, 80);
        scene.insert(id(2), Node::new(window, ParentRef::Widget(id(1)), at));
        let mut hidden = Node::new(window, ParentRef::Widget(id(1)), at);
        hidden.visible = false;
        scene.insert(id(3), hidden);
        scene
    }

    fn sorted(areas: Option<Vec<Rect>>) -> Option<Vec<(i32, i32)>> {
        let mut corners: Vec<_> = areas?.iter().map(|r| (r.left, r.top)).collect();
        corners.sort_unstable();
        Some(corners)
    }

    #[test]
    fn hiding_repaints_what_showed_and_showing_what_now_shows() {
        let mut scene = scene();
        let both = Some(vec![(PARENT.left, PARENT.top), (CHILD.left, CHILD.top)]);
        assert_eq!(sorted(scene.set_visible(id(1), false)), both);
        assert_eq!(sorted(scene.set_visible(id(1), true)), both);
    }

    #[test]
    fn an_unchanged_value_repaints_nothing() {
        let mut scene = scene();
        assert_eq!(scene.set_visible(id(1), true), None);
        assert_eq!(scene.set_enabled(id(1), true), None);
        assert_eq!(scene.set_clip(id(1), None), None);
        assert_eq!(scene.set_text(id(1), ""), None);
        assert_eq!(scene.set_text(id(1), "new"), Some(vec![PARENT]));
        assert_eq!(scene.set_text(id(1), "new"), None);
        assert_eq!(scene.get(id(1)).map(|node| node.text.as_str()), Some("new"));
    }

    #[test]
    fn a_change_to_a_hidden_node_repaints_nothing() {
        let mut scene = scene();
        assert_eq!(scene.shown_area(id(2)), Some(CHILD));
        scene.set_visible(id(1), false);
        assert_eq!(scene.shown_area(id(2)), None);
        assert_eq!(scene.set_text(id(2), "new"), Some(Vec::new()));
        assert_eq!(scene.set_enabled(id(1), false), Some(Vec::new()));
        assert_eq!(scene.set_visible(id(2), false), Some(Vec::new()));
    }
}
