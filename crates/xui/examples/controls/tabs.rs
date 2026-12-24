//! Demonstrates the portable [`Tabs`] container: each page holds a label laid
//! out by its own layout, and changing tab, or clicking one with the middle
//! button, updates a result label.
//!
//! Run with:
//!
//! ```text
//! cargo run -p xui --example control_tabs
//! ```

use xui::prelude::*;

#[derive(Clone)]
enum Msg {
    Tab(usize),
    MiddleClick(usize),
}

#[derive(Default)]
struct Demo {
    result: Handle<Label<Msg>>,
}

impl App for Demo {
    type Msg = Msg;

    fn update(&mut self, msg: Msg, _ui: &mut Ui<Msg>) {
        let (what, index) = match msg {
            Msg::Tab(index) => ("Tab", index),
            Msg::MiddleClick(index) => ("Middle click on tab", index),
        };
        let name = if index == 0 { "General" } else { "Advanced" };
        let text = format!("{what} {index}: {name}");
        self.result.get().set_text(&text);
    }
}

fn main() -> Result<()> {
    xui::app("Tabs demo").size(520, 360).run(|ui| {
        let demo = Demo::default();
        ui.root(
            column().padding(16).gap(8).children((
                tabs()
                    .page("General", column().child(label("General page")))
                    .page("Advanced", column().child(label("Advanced page")))
                    .on_change(Msg::Tab)
                    .on_middle_click(Msg::MiddleClick)
                    .height(224),
                label("Tab 0: General").bind(&demo.result),
            )),
        )?;
        Ok(demo)
    })
}
