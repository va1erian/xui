//! A [`BitmapIcon`] paints its own pixels in a popup's icon column, at the
//! picture nearest the DPI's icon size, light and dark, faded when its entry
//! is disabled; an empty handle leaves the column blank.

use xui_canvas::snapshot::{Snapshot, render};
use xui_core::app::{App, Ui};
use xui_core::icon::{BitmapIcon, Lucide};
use xui_core::image::Image;
use xui_core::widget::{Menu, MenuId};
use xui_core::{Dip, Theme};

const RED: [u8; 4] = [220, 40, 40, 255];

struct Demo(#[allow(dead_code)] Menu<()>);

impl App for Demo {
    type Msg = ();

    fn update(&mut self, _msg: (), _ui: &mut Ui<()>) {}
}

fn solid(side: u32) -> Image {
    Image::from_rgba(side, side, RED.repeat((side * side) as usize)).expect("image")
}

/// A context menu at (10, 10) DIP: a bitmap on row 0, a Lucide outline on row
/// 1, the bitmap disabled on row 2 and an empty handle on row 3.
fn shot(theme: Theme, dpi: u32, icon: BitmapIcon) -> Image {
    let scale = move |dip: i32| dip * dpi as i32 / 96;
    let empty = BitmapIcon::empty();
    render(
        Snapshot::new(Dip(240.0), Dip(150.0)).theme(theme).dpi(dpi),
        move |ui| {
            let menu = Menu::context(ui).build(|m| {
                m.item(MenuId::new(1), "Save").icon(icon);
                m.item(MenuId::new(2), "Copy").icon(Lucide::Copy);
                m.item(MenuId::new(3), "Print").icon(icon);
                m.item(MenuId::new(4), "Later").icon(empty);
            });
            menu.set_enabled(MenuId::new(3), false);
            menu.show_context(scale(10), scale(10));
            Demo(menu)
        },
    )
    .expect("a snapshot")
}

/// The centre pixel of row `row`'s icon slot (see `menu_icons.rs`).
fn centre(image: &Image, dpi: u32, row: u32) -> [u8; 4] {
    let s = |v: u32| v * dpi / 96;
    image
        .pixel(s(10 + 3 + 8), s(10 + 5 + 24 * row + 4 + 8))
        .expect("pixel in bounds")
}

#[test]
fn bitmap_icons_paint_their_own_pixels_light_and_dark_at_every_dpi() {
    let icon = BitmapIcon::from_images([solid(16), solid(32)]);
    for dpi in [96, 144, 192] {
        for (name, theme) in [("light", Theme::light()), ("dark", Theme::dark())] {
            let image = shot(theme, dpi, icon);
            if dpi == 192 {
                let out = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
                    .join(format!("menu_bitmap_icons_{name}.png"));
                image.save_png(&out).expect("save");
            }
            let s = |v: u32| v * dpi / 96;
            let background = image
                .pixel(s(10 + 120), s(10 + 5 + 24 * 3 + 12))
                .expect("background");
            assert_eq!(
                centre(&image, dpi, 0),
                RED,
                "{dpi} dpi: the picture's own colour"
            );
            let faded = centre(&image, dpi, 2);
            assert_ne!(faded, RED, "{dpi} dpi: a disabled picture is faded");
            assert_ne!(faded, background, "{dpi} dpi: but still shows");
            assert_eq!(
                centre(&image, dpi, 3),
                background,
                "{dpi} dpi: empty is blank"
            );
        }
    }
    icon.release();
}
