//! Tool palettes that leave the window: a `DockArea` with `.detachable()`, whose
//! floating panels are desktop windows of their own.
//!
//! Drag a panel by its caption out of the window, onto another monitor if there
//! is one, and back near a side to dock it. The checkbox keeps the palettes
//! inside the window instead, as on a backend without such windows.
//!
//! ```text
//! cargo run -p xui-d2d --example d2d_palettes
//! ```
//!
//! `XUI_DEMO_THEME=dark` starts it dark.

#[cfg(windows)]
mod demo {
    use std::rc::Rc;

    use xui_core::prelude::*;
    use xui_core::{Color, Theme};
    use xui_d2d::D2dBackend;

    #[derive(Clone)]
    enum Msg {
        Detach(bool),
        Dark(bool),
        Reset,
        Open(&'static str),
        Tool(usize),
        Brush(usize),
        Size(f64),
        Color(Color),
        Rearranged,
    }

    const PALETTES: [(&str, &str); 3] = [
        ("tools", "Tools"),
        ("colors", "Colors"),
        ("layers", "Layers"),
    ];

    #[derive(Default)]
    struct Palettes {
        dock: Handle<DockArea<Msg>>,
        status: Handle<Label<Msg>>,
    }

    impl Palettes {
        /// Which palettes are windows of their own.
        fn outside(&self) -> String {
            let dock = self.dock.get();
            let out: Vec<&str> = PALETTES
                .iter()
                .filter(|(key, _)| dock.is_detached(key))
                .map(|(_, title)| *title)
                .collect();
            if out.is_empty() {
                "No palette has a window of its own".to_owned()
            } else {
                format!("In windows of their own: {}", out.join(", "))
            }
        }
    }

    impl App for Palettes {
        type Msg = Msg;

        fn update(&mut self, msg: Msg, ui: &mut Ui<Msg>) {
            let dock = self.dock.get();
            let note = match msg {
                Msg::Detach(on) => {
                    dock.set_detachable(on);
                    self.outside()
                }
                Msg::Dark(dark) => {
                    ui.set_theme(theme(dark));
                    self.outside()
                }
                Msg::Reset => {
                    dock.reset();
                    self.outside()
                }
                Msg::Open(key) => {
                    dock.set_open(key, true);
                    self.outside()
                }
                Msg::Rearranged => self.outside(),
                Msg::Tool(index) => format!("Tool {}", index + 1),
                Msg::Brush(index) => format!("Brush {}", index + 1),
                Msg::Size(size) => format!("Size {size:.0}"),
                Msg::Color(color) => format!("Color {color:?}"),
            };
            self.status.get().set_text(&note);
        }
    }

    fn theme(dark: bool) -> Theme {
        if dark {
            Theme::nightfall()
        } else {
            Theme::daylight()
        }
    }

    fn tools() -> Layout<Msg> {
        column().padding(8).gap(8).children((
            radio_group(&["Select", "Brush", "Eraser"]).on_select(Msg::Tool),
            combo_box(&["Round", "Flat", "Chalk"]).on_select(Msg::Brush),
            slider(1.0, 64.0).on_change(Msg::Size),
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
                .on_select(Msg::Color)
                .height(72),
        )
    }

    fn layers() -> Layout<Msg> {
        let names = list().then(|list| {
            list.set_items(&["Sketch", "Ink", "Background"]);
            list.select(Some(1));
            list
        });
        column().padding(8).child(names.fill(1))
    }

    fn document() -> Layout<Msg> {
        let text = "Drag a palette by its caption out of this window.";
        column().padding(16).child(
            multiline_edit()
                .then(move |edit| {
                    edit.set_text(text);
                    edit
                })
                .fill(1),
        )
    }

    pub fn main() -> Result<()> {
        let dark = std::env::var("XUI_DEMO_THEME").is_ok_and(|theme| theme == "dark");
        xui_core::app("Detachable palettes")
            .size(560, 380)
            .backend(Rc::new(D2dBackend::new()))
            .run(move |ui| {
                ui.set_theme(theme(dark));
                let demo = Palettes::default();
                let mut buttons: Vec<Entry<Msg>> = PALETTES
                    .iter()
                    .map(|&(key, title)| button(title).on_click(Msg::Open(key)).into_entry())
                    .collect();
                buttons.push(button("Reset").on_click(Msg::Reset).into_entry());
                buttons.push(
                    checkbox("Windows of their own")
                        .checked(true)
                        .on_toggle(Msg::Detach)
                        .into_entry(),
                );
                buttons.push(
                    checkbox("Dark")
                        .checked(dark)
                        .on_toggle(Msg::Dark)
                        .into_entry(),
                );
                let area = dock_area(document())
                    .panel(dock_panel("tools", "Tools", tools()).size(150, 190))
                    .panel(
                        dock_panel("colors", "Colors", colors())
                            .size(180, 120)
                            .floating(560, -40),
                    )
                    .panel(
                        dock_panel("layers", "Layers", layers())
                            .size(180, 170)
                            .floating(580, 110),
                    )
                    .detachable()
                    .on_change(Msg::Rearranged)
                    .bind(&demo.dock);
                ui.root(column().padding(12).gap(8).children((
                    row().gap(8).children(buttons),
                    area.fill(1),
                    label("").bind(&demo.status),
                )))?;
                demo.status.get().set_text(&demo.outside());
                Ok(demo)
            })
    }
}

#[cfg(windows)]
fn main() -> xui_core::prelude::Result<()> {
    demo::main()
}

#[cfg(not(windows))]
fn main() {
    println!("xui-d2d is a Windows backend.");
}
