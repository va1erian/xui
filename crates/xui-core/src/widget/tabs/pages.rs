#![forbid(unsafe_code)]

//! Pages built from a layout, and [`Placeable`] for [`Tabs`].

use super::{STRIP, Tabs, relayout};
use crate::app::Ui;
use crate::arrange::Layout;
use crate::backend::{Result, WidgetId};
use crate::geometry::{Rect, Size};
use crate::layout::Constraints;
use crate::widget::{Panel, Placeable};

impl<M: 'static> Tabs<M> {
    /// Appends `title`'s page holding `content`: its widgets are created in a
    /// panel that fills the page and kept placed as the container resizes.
    pub fn add_layout_page(&self, title: &str, content: Layout<M>) -> Result<()> {
        let panel = Panel::plain(&self.scoped, Rect::default())?;
        let mounted = self.scoped.mount_in(panel.id(), content)?;
        self.add_page(title, &[panel.id()]);
        self.layouts.borrow_mut().push((panel, mounted));
        Ok(())
    }

    /// Drops the layouts in the panels among `children`, returning the others.
    pub(super) fn drop_layouts(&self, children: Vec<WidgetId>) -> Vec<WidgetId> {
        let (gone, kept): (Vec<_>, Vec<_>) = self
            .layouts
            .take()
            .into_iter()
            .partition(|(panel, _)| children.contains(&panel.id()));
        self.layouts.replace(kept);
        let own: Vec<WidgetId> = gone.iter().map(|(panel, _)| panel.id()).collect();
        // Out of the borrow: a widget may do anything as it drops. The
        // widgets go before the panel they are in.
        for (panel, mounted) in gone {
            drop(mounted);
            drop(panel);
        }
        children
            .into_iter()
            .filter(|id| !own.contains(id))
            .collect()
    }
}

impl<M: 'static> Placeable<M> for Tabs<M> {
    fn id(&self) -> WidgetId {
        Tabs::id(self)
    }

    /// The strip above the largest page a layout fills.
    fn measure(&self, _ui: &Ui<M>, constraints: Constraints) -> Size {
        let page = self
            .layouts
            .borrow()
            .iter()
            .map(|(_, mounted)| mounted.preferred_size())
            .fold(Size::new(0, 0), |most, size| {
                Size::new(most.width.max(size.width), most.height.max(size.height))
            });
        Size::new(
            page.width,
            page.height
                .saturating_add(STRIP.to_px(constraints.dpi).value()),
        )
    }

    fn placed(&self, _ui: &Ui<M>, _rect: Rect) {
        relayout(&self.scoped, &self.shared);
    }
}
