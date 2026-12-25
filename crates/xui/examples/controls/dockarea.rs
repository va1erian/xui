//! Demonstrates the portable [`DockArea`]: panels docked around a document and
//! floating over it, buttons that reopen a closed one or reset the
//! arrangement, and a label that says what the last change was.
//!
//! Drag a panel by its caption to move it, drag a divider or a floating
//! panel's border to resize it, and double-click a caption to float or dock
//! it. On a backend with such windows a floating panel can leave this one:
//! the `d2d_palettes` example of `xui-d2d` shows that.
//!
//! Run with:
//!
//! ```text
//! cargo run -p xui --example control_dockarea
//! ```

use xui::prelude::*;
use xui::{DockLength, DockState};

#[derive(Clone)]
enum Msg {
    Open(&'static str),
    Reset,
    Rearranged,
    Tool(usize),
}

/// The panels' keys and titles.
const PANELS: [(&str, &str); 4] = [
    ("tools", "Tools"),
    ("colors", "Colors"),
    ("layers", "Layers"),
    ("notes", "Notes"),
];

#[derive(Default)]
struct Demo {
    dock: Handle<DockArea<Msg>>,
    status: Handle<Label<Msg>>,
    /// The arrangement as last reported, to tell what a change did.
    last: DockState,
}

impl App for Demo {
    type Msg = Msg;

    fn update(&mut self, msg: Msg, _ui: &mut Ui<Msg>) {
        let dock = self.dock.get();
        let note = match msg {
            Msg::Open(key) => {
                dock.set_open(key, true);
                format!("Opened {}", title(key))
            }
            Msg::Reset => {
                dock.reset();
                "Layout reset".to_string()
            }
            Msg::Rearranged => describe(&self.last, &dock.state()),
            Msg::Tool(index) => format!("Tool {}", index + 1),
        };
        self.last = dock.state();
        self.status.get().set_text(&note);
    }
}

fn title(key: &str) -> &str {
    PANELS
        .iter()
        .find(|(known, _)| *known == key)
        .map_or(key, |(_, title)| title)
}

/// What the user did to turn `before` into `after`.
fn describe(before: &DockState, after: &DockState) -> String {
    for panel in &after.panels {
        let Some(old) = before.panels.iter().find(|old| old.key == panel.key) else {
            continue;
        };
        let name = title(&panel.key);
        if old.open && !panel.open {
            return format!("Closed {name}");
        }
        if panel.floating && !old.floating {
            return format!("Floated {name}");
        }
        if !panel.floating && (old.floating || old.side != panel.side) {
            return format!("Docked {name} at the {:?}", panel.side);
        }
        if panel.floating && old.float != panel.float {
            return format!("Moved or resized {name}");
        }
    }
    "Layout changed".to_string()
}

fn tools() -> Layout<Msg> {
    column().padding(8).gap(8).children((
        radio_group(&["Select", "Brush", "Eraser"]).on_select(Msg::Tool),
        checkbox("Snap"),
    ))
}

fn colors() -> Layout<Msg> {
    let palette = [
        Color::hex(0x00_78_D4),
        Color::hex(0x00_B2_94),
        Color::hex(0x10_7C_10),
        Color::hex(0xFF_B9_00),
        Color::hex(0xE8_11_23),
        Color::hex(0x87_64_B8),
    ];
    column().padding(8).child(
        color_picker(&palette)
            .columns(3)
            .selected(palette[0])
            .height(72),
    )
}

fn layers() -> Layout<Msg> {
    column().padding(8).child(
        list()
            .then(|list| {
                list.set_items(&["Sketch", "Ink", "Background"]);
                list.select(Some(1));
                list
            })
            .fill(1),
    )
}

fn notes() -> Layout<Msg> {
    column().padding(8).child(
        multiline_edit()
            .then(|notes| {
                notes.set_text("Floats over the page.");
                notes
            })
            .fill(1),
    )
}

fn document() -> Layout<Msg> {
    column().padding(16).gap(8).children((
        label("Untitled drawing").title(),
        label("Drag a panel by its caption."),
        multiline_edit()
            .then(|text| {
                text.set_text("The content in the middle takes what the sides leave.");
                text
            })
            .fill(1),
    ))
}

fn main() -> Result<()> {
    xui::app("DockArea demo").size(760, 520).run(|ui| {
        let mut demo = Demo::default();
        let mut buttons: Vec<Entry<Msg>> = PANELS
            .iter()
            .map(|&(key, title)| button(title).on_click(Msg::Open(key)).into_entry())
            .collect();
        buttons.push(button("Reset layout").on_click(Msg::Reset).into_entry());
        ui.root(
            column().padding(16).gap(8).children((
                row().gap(8).children(buttons),
                dock_area(document())
                    .panel(dock_panel("tools", "Tools", tools()).size(120, 200))
                    .panel(
                        dock_panel("colors", "Colors", colors())
                            .side(DockSide::Right)
                            .size(180, 160)
                            .length(DockLength::Fixed(Dip(140.0))),
                    )
                    .panel(
                        dock_panel("layers", "Layers", layers())
                            .side(DockSide::Right)
                            .size(180, 200),
                    )
                    .panel(
                        dock_panel("notes", "Notes", notes())
                            .size(200, 140)
                            .floating(220, 250),
                    )
                    .detachable()
                    .on_change(Msg::Rearranged)
                    .bind(&demo.dock)
                    .fill(1),
                label("Layout unchanged").bind(&demo.status),
            )),
        )?;
        demo.last = demo.dock.get().state();
        Ok(demo)
    })
}
