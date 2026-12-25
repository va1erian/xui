#![forbid(unsafe_code)]

//! [`dock_area`]: a layout with panels docked around it.

use super::{Build, Entry, Handle, IntoEntry, Layout, build};
use crate::units::Dip;
use crate::widget::{DockArea, DockLength, DockPanelState, DockSide};

/// The place and size a panel floats at when its builder names none.
const FLOAT: [Dip; 4] = [Dip(48.0), Dip(48.0), Dip(200.0), Dip(240.0)];

/// How far apart the panels of one area float at first.
const CASCADE: Dip = Dip(24.0);

/// `center` with panels docked at its sides, which the user moves to another
/// side, floats over the center, resizes and closes. Give it the space with
/// [`fill`](super::LayoutExt::fill).
///
/// ```ignore
/// dock_area(column().child(canvas.fill(1)))
///     .panel(dock_panel("tools", "Tools", tools).size(72, 300))
///     .panel(dock_panel("layers", "Layers", layers).side(DockSide::Right))
///     .on_change(Msg::Rearranged)
///     .bind(&self.dock)
///     .fill(1)
/// ```
pub fn dock_area<M: 'static>(center: Layout<M>) -> DockAreaBuild<M> {
    DockAreaBuild {
        build: build(move |ui| DockArea::new(ui, Default::default(), center)),
        panels: Vec::new(),
    }
}

/// The builder [`dock_area`] returns.
pub struct DockAreaBuild<M: 'static> {
    build: Build<DockArea<M>, M>,
    panels: Vec<DockPanelBuild<M>>,
}

impl<M: 'static> DockAreaBuild<M> {
    /// Adds a panel. Panels docked at one side follow one another in the order
    /// they are added. Mounting fails when two have the same key.
    pub fn panel(mut self, mut panel: DockPanelBuild<M>) -> DockAreaBuild<M> {
        if !panel.state.floating {
            // Floated one after the other, the panels do not hide each other.
            let step = CASCADE.value() * self.panels.len() as f32;
            for at in &mut panel.state.float[..2] {
                *at = Dip(at.value() + step);
            }
        }
        self.panels.push(panel);
        self
    }

    /// Raises `msg` when the user has moved, docked, floated, resized or
    /// closed a panel; [`DockArea::state`] tells how things are now.
    pub fn on_change(mut self, msg: M) -> DockAreaBuild<M>
    where
        M: Clone,
    {
        self.build = self
            .build
            .then(move |area| area.on_change(move || Some(msg.clone())));
        self
    }

    /// Makes the floating panels windows of their own, which the user can drag
    /// out of the window and back in: see [`DockArea::set_detachable`].
    pub fn detachable(mut self) -> DockAreaBuild<M> {
        self.build = self.build.then(|area| {
            area.set_detachable(true);
            area
        });
        self
    }

    /// Fills `handle` with the area when it is created.
    pub fn bind(mut self, handle: &Handle<DockArea<M>>) -> DockAreaBuild<M> {
        self.build = self.build.bind(handle);
        self
    }
}

impl<M: 'static> IntoEntry<M> for DockAreaBuild<M> {
    fn into_entry(self) -> Entry<M> {
        let panels = self.panels;
        self.build
            .then_with(move |area, _| {
                for panel in panels {
                    area.add_panel(panel.state, panel.title, panel.content)?;
                }
                Ok(area)
            })
            .into_entry()
    }
}

/// A panel titled `title` holding `content`, for [`DockAreaBuild::panel`]. It
/// starts docked at the left; `key` names it in the program and in a stored
/// [`DockState`](crate::widget::DockState).
pub fn dock_panel<M: 'static>(
    key: impl Into<String>,
    title: impl Into<String>,
    content: Layout<M>,
) -> DockPanelBuild<M> {
    DockPanelBuild {
        state: DockPanelState {
            key: key.into(),
            open: true,
            floating: false,
            side: DockSide::Left,
            length: DockLength::Fill(1.0),
            float: FLOAT,
        },
        title: title.into(),
        content,
    }
}

/// The builder [`dock_panel`] returns.
pub struct DockPanelBuild<M: 'static> {
    state: DockPanelState,
    title: String,
    content: Layout<M>,
}

impl<M: 'static> DockPanelBuild<M> {
    /// Docks the panel at `side`.
    pub fn side(mut self, side: DockSide) -> DockPanelBuild<M> {
        self.state.side = side;
        self
    }

    /// The size of the panel while it floats. A side starts as wide (or, at
    /// the top and bottom, as tall) as its largest panel.
    pub fn size(mut self, width: impl Into<Dip>, height: impl Into<Dip>) -> DockPanelBuild<M> {
        [self.state.float[2], self.state.float[3]] = [width.into(), height.into()];
        self
    }

    /// How much of its side the panel takes while docked: by default an equal
    /// share with the others.
    pub fn length(mut self, length: DockLength) -> DockPanelBuild<M> {
        self.state.length = length;
        self
    }

    /// Starts the panel floating at `(x, y)` from the area's corner.
    pub fn floating(mut self, x: impl Into<Dip>, y: impl Into<Dip>) -> DockPanelBuild<M> {
        self.state.floating = true;
        [self.state.float[0], self.state.float[1]] = [x.into(), y.into()];
        self
    }

    /// Starts the panel closed.
    pub fn closed(mut self) -> DockPanelBuild<M> {
        self.state.open = false;
        self
    }
}
