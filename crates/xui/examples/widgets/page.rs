//! The gallery's layout: four columns of widgets, with the status lines
//! under the first two.

use xui::Lucide;
use xui::prelude::*;
use xui_core::Color;
use xui_core::image::Image;
use xui_core::widget::Glyph;

use crate::{Msg, menus};

/// The widgets the app changes after it starts.
#[derive(Default)]
pub struct Parts {
    pub echo: Handle<Label<Msg>>,
    pub status: Handle<StatusBar<Msg>>,
    pub bar: Handle<ProgressBar<Msg>>,
    pub link: Handle<Hyperlink<Msg>>,
    pub menu: Handle<Menu<Msg>>,
    pub dock: Handle<DockArea<Msg>>,
}

/// The whole window; `dark` starts the theme choice on `Dark`.
pub fn page(parts: &Parts, dark: bool) -> Layout<Msg> {
    let left = column().gap(8).children((
        row()
            .gap(20)
            .children((controls(parts, dark).fill(1), views(parts).fill(1)))
            .fill(1),
        separator(),
        status_bar(&["Ready", ""]).bind(&parts.status),
        material_status_bar(&["Native", "light"]),
        label("Edit: ").bind(&parts.echo),
    ));
    row().padding(16).gap(20).children((
        left.width(748),
        containers(parts).width(236),
        colors().width(240),
    ))
}

/// The first column: text, choices and values.
fn controls(parts: &Parts, dark: bool) -> Layout<Msg> {
    let buttons = vec![button("Context menu").on_click(Msg::ContextMenu).width(174)];
    column().gap(8).children((
        label("xui widgets"),
        edit().text("type here").on_change(Msg::Edit),
        number_field(0.0, 100.0, 5.0)
            .then(|field| field.on_commit(|value| Some(Msg::Number(value)))),
        row().gap(10).children((
            checkbox("Enabled").on_toggle(Msg::Check).width(134),
            toggle_button("Bold").on_toggle(Msg::Toggle).fill(1),
        )),
        radio_group(&["Small", "Medium", "Large"]).on_select(Msg::Radio),
        combo_box(&["Alpha", "Beta", "Gamma"]).on_select(Msg::Combo),
        slider(0.0, 100.0).on_change(Msg::Slide).then(|slider| {
            slider.set_value(40.0);
            slider
        }),
        progress(100).value(40).bind(&parts.bar),
        hyperlink("Open docs").on_click(Msg::Link).bind(&parts.link),
        row().gap(10).children((
            radio_group(&["Light", "Dark"])
                .selected(usize::from(dark))
                .on_select(Msg::Theme)
                .fill(1),
            // Off, every animated widget on the page changes at once.
            checkbox("Animations")
                .checked(true)
                .on_toggle(Msg::Animations),
        )),
        menus::top(),
        row().gap(8).children(buttons),
    ))
}

/// The second column: the menu bar, item views and grouping containers.
fn views(parts: &Parts) -> Layout<Msg> {
    column().gap(8).children((
        menus::bar().bind(&parts.menu),
        list()
            .then(|list| {
                list.set_items(&["Inbox", "Sent", "Drafts", "Archive"]);
                list.select(Some(0));
                list.on_select(|index| Some(Msg::List(index)))
            })
            .height(112),
        tree_view()
            .rows([
                TreeRow::new("Inbox", 0)
                    .expandable(true)
                    .expanded(true)
                    .icon(Glyph::Folder),
                TreeRow::new("Work", 1).icon(Glyph::Tag),
                TreeRow::new("Home", 1).icon(art_image()),
                TreeRow::new("Archive", 0)
                    .expandable(true)
                    .icon(Glyph::History),
            ])
            .on_select(Msg::Tree)
            .height(96),
        group(
            "Group",
            column()
                .padding(8)
                .child(checkbox("Inside the group").on_toggle(Msg::Check)),
        ),
        multiline_edit()
            .then(|notes| {
                notes.set_text("Notes…");
                notes
            })
            .height(64),
        panel(column().padding(12).child(label("In a panel"))).height(68),
        toolbar()
            .item(Lucide::FilePlus, "New")
            .item(Lucide::FolderOpen, "Open")
            .separator()
            .item_with_text(Lucide::Save, "Save", "Save")
            .on_click(Msg::Tool),
    ))
}

/// The third column: a scroll view, tabs and a split, each holding labels,
/// and a dock area.
fn containers(parts: &Parts) -> Layout<Msg> {
    let rows: Vec<Entry<Msg>> = (1..=6)
        .map(|row| label(format!("Scroll row {row}")).height(46))
        .collect();
    column().gap(12).children((
        scroll(column().children(rows))
            .on_scroll(|offset| Msg::Scroll(offset.value()))
            .height(144),
        tabs()
            .page("General", column().child(label("General settings")))
            .page("Advanced", column().child(label("Advanced settings")))
            .on_change(Msg::Tab)
            .height(128),
        split(
            column().child(label("Left pane")),
            column().child(label("Right pane")),
        )
        .min(60, 60)
        .position(110)
        .on_moved(|position| Msg::SplitPane(position.value()))
        .height(104),
        docking(parts).fill(1),
    ))
}

/// A panel docked at each side of a button that puts them back, and one
/// floating over it.
fn docking(parts: &Parts) -> Layout<Msg> {
    let text = |text: &str| column().padding(6).child(label(text));
    column().child(
        dock_area(
            column()
                .padding(4)
                .child(button("Reset").on_click(Msg::DockReset)),
        )
        .panel(dock_panel("tools", "Tools", text("Brush")).size(72, 80))
        .panel(
            dock_panel("layers", "Layers", text("Ink"))
                .side(DockSide::Right)
                .size(72, 80),
        )
        .panel(
            dock_panel("notes", "Notes", text("Floating"))
                .size(110, 68)
                .floating(62, 120),
        )
        // On the Direct2D backend, "Notes" is a window of its own.
        .detachable()
        .on_change(Msg::Docked)
        .bind(&parts.dock)
        .fill(1),
    )
}

/// The fourth column: colour choosers, the dialog button and an icon view.
fn colors() -> Layout<Msg> {
    let palette = [
        Color::hex(0x00_78_D4),
        Color::hex(0x00_B2_94),
        Color::hex(0x10_7C_10),
        Color::hex(0xFF_B9_00),
        Color::hex(0xFF_8C_00),
        Color::hex(0xE8_11_23),
        Color::hex(0x87_64_B8),
        Color::hex(0x4C_4A_48),
    ];
    column().gap(12).children((
        color_picker(&palette)
            .columns(4)
            .selected(palette[0])
            .on_select(Msg::Swatch)
            .height(72),
        button("Show dialog").on_click(Msg::DialogOpen),
        color_panel()
            .color(Color::hex(0x87_64_B8))
            .on_change(Msg::Panel)
            .height(252),
        // Multi-select, so the rubber band, Ctrl+A and dragging a selection
        // can be tried here.
        icon_view(&[
            "Documents",
            "Pictures",
            "Music",
            "Videos",
            "Downloads",
            "Projects",
        ])
        .then(|view| view.multi_select(true))
        .on_select(Msg::Icon)
        .fill(1),
    ))
}

/// A 16x16 two-tone artwork icon built in memory, so the gallery exercises an
/// `Image` row icon (and the backend's decoded-image cache) beside the glyphs.
fn art_image() -> Image {
    let mut pixels = Vec::new();
    for y in 0..16 {
        for x in 0..16 {
            let (r, g, b) = if (x / 4 + y / 4) % 2 == 0 {
                (0x7A, 0xC8, 0xE8)
            } else {
                (0x2A, 0x62, 0xA8)
            };
            pixels.extend_from_slice(&[r, g, b, 255]);
        }
    }
    Image::from_rgba(16, 16, pixels).expect("16x16 RGBA")
}
