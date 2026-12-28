//! An app in a web page: text fields, a list that opens over them, a second
//! window and a canvas of the app's own, on the same code as on a desktop.
//!
//! ```text
//! cargo build -p xui --example web --target wasm32-unknown-unknown
//! wasm-bindgen --target web --out-dir target/web target/wasm32-unknown-unknown/debug/examples/web.wasm
//! ```
//!
//! Copy `index.html` from this folder and a font, as `font.ttf`, beside the result
//! and serve the folder. `cargo run -p xui --example web` runs it on the desktop.

use xui::prelude::*;
use xui_core::app::WindowHandle;
use xui_core::backend::{PlatformSpec, WidgetId};

#[derive(Clone)]
enum Msg {
    Typed(String),
    Chosen(usize),
    Open,
    Tick,
}

struct Demo {
    status: Handle<Label<Msg>>,
    second: Option<WindowHandle<()>>,
    surface: Handle<Label<Msg>>,
    ticks: u32,
}

struct Second;

impl App for Second {
    type Msg = ();

    fn update(&mut self, _msg: (), _ui: &mut Ui<()>) {}
}

impl App for Demo {
    type Msg = Msg;

    fn update(&mut self, msg: Msg, ui: &mut Ui<Msg>) {
        let say = |text: &str| self.status.get().set_text(text);
        match msg {
            Msg::Typed(text) => say(&format!("Typed: {text}")),
            Msg::Chosen(index) => say(&format!("Chosen: {index}")),
            Msg::Open => {
                let spec = PlatformSpec::new("Second window").size(Dip(300.0), Dip(160.0));
                let opened = ui.open_window(spec, |ui| {
                    let text = column().padding(16).children((label("Drag me"), edit()));
                    ui.root(text).expect("the second window's widgets");
                    Second
                });
                self.second = opened.ok();
            }
            Msg::Tick => {
                self.ticks += 1;
                draw(ui, self.surface.get().id(), self.ticks);
            }
        }
    }
}

/// Colours the canvas of the node, which only a page has.
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
fn draw(ui: &Ui<Msg>, node: WidgetId, ticks: u32) {
    use wasm_bindgen::JsCast;

    if ui.native_surface(node).is_none() {
        return;
    }
    let page = web_sys::window().and_then(|window| window.document());
    let found = page.and_then(|page| page.query_selector("canvas[data-raw-handle]").ok()?);
    let canvas = found.and_then(|found| found.dyn_into::<web_sys::HtmlCanvasElement>().ok());
    let Some(canvas) = canvas else {
        return;
    };
    let context = canvas.get_context("2d").ok().flatten();
    let context = context.and_then(|c| c.dyn_into::<web_sys::CanvasRenderingContext2d>().ok());
    if let Some(context) = context {
        context.set_fill_style_str(&format!("hsl({}, 70%, 45%)", ticks % 360));
        context.fill_rect(0.0, 0.0, canvas.width().into(), canvas.height().into());
    }
}

#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
fn draw(_ui: &Ui<Msg>, _node: WidgetId, _ticks: u32) {}

fn start() -> Result<()> {
    xui::app("xui in a page").size(560, 420).run(|ui| {
        let status: Handle<Label<Msg>> = Handle::new();
        let first: Handle<Edit<Msg>> = Handle::new();
        let surface: Handle<Label<Msg>> = Handle::new();
        ui.root(
            column().padding(16).gap(12).children((
                label("Ready").bind(&status),
                edit().on_change(Msg::Typed).bind(&first),
                combo_box(&["One", "Two", "Three"]).on_select(Msg::Chosen),
                button("Open a window").on_click(Msg::Open).size(160, 32),
                label("Only a page has a canvas here")
                    .bind(&surface)
                    .size(320, 140),
            )),
        )?;
        first.get().focus();
        ui.set_native_surface(surface.get().id(), true);
        ui.set_timer(16);
        ui.on_timer(|_| Some(Msg::Tick));
        Ok(Demo {
            status,
            second: None,
            surface,
            ticks: 0,
        })
    })
}

/// Starts the app with the font that the page fetched.
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn start_with(font: Vec<u8>) -> std::result::Result<(), String> {
    std::panic::set_hook(Box::new(|panic| {
        web_sys::console::error_1(&panic.to_string().into());
    }));
    xui_canvas::add_font(font);
    start().map_err(|error| error.to_string())
}

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
fn main() {
    // The page calls `start_with` once it has a font.
}

#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
fn main() -> Result<()> {
    start()
}
