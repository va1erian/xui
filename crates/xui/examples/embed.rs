//! One app, shown in a tab or in a window of its own: drag its tab out of the
//! strip to detach it, and press its button to attach it again. What it
//! counted moves along.
//!
//! Run with:
//!
//! ```text
//! cargo run -p xui --example embed
//! ```
//!
//! `XUI_DEMO_AUTOCLOSE_MS` makes it quit itself; `XUI_SNAPSHOT=<dir>` saves a
//! light and a dark screenshot instead of opening a window.

use std::cell::Cell;
use std::rc::Rc;

use xui::backend::PlatformSpec;
use xui::prelude::*;
use xui::widget::{HasText, Label, Tabs};
use xui::{Embedded, WindowHandle};

/// The app that moves: a counter.
struct Counter {
    count: Rc<Cell<u32>>,
    shown: Handle<Label<CounterMsg>>,
}

#[derive(Clone, Copy)]
enum CounterMsg {
    Add,
    Move,
}

impl Counter {
    fn build(ui: &mut Ui<CounterMsg>, count: Rc<Cell<u32>>, action: &str) -> Result<Counter> {
        let shown = Handle::new();
        ui.root(column().padding(16).gap(12).children((
            label(format!("Counted {}", count.get())).bind(&shown),
            button("Count").primary().on_click(CounterMsg::Add),
            button(action).on_click(CounterMsg::Move),
        )))?;
        ui.on_close(|| Some(CounterMsg::Move));
        Ok(Counter { count, shown })
    }
}

impl App for Counter {
    type Msg = CounterMsg;

    fn update(&mut self, msg: CounterMsg, ui: &mut Ui<CounterMsg>) {
        match msg {
            CounterMsg::Add => {
                self.count.set(self.count.get() + 1);
                let text = format!("Counted {}", self.count.get());
                self.shown.get().set_text(&text);
            }
            CounterMsg::Move => ui.close(),
        }
    }
}

struct Host {
    tabs: Handle<Tabs<Msg>>,
    count: Rc<Cell<u32>>,
    window: Option<WindowHandle<CounterMsg>>,
}

#[derive(Clone, Copy)]
enum Msg {
    /// A tab was dragged out, or the counter closed in its tab.
    Detach(usize),
    /// Looks for the window having closed.
    Tick,
}

const COUNTER_PAGE: usize = 1;

impl Host {
    fn attach(&self) -> Result<()> {
        let count = Rc::clone(&self.count);
        let counter = build(move |ui: &Ui<Msg>| {
            let mut problem = None;
            let counter: Embedded<Msg, CounterMsg> = ui.embed(|ui| {
                Counter::build(ui, Rc::clone(&count), "Detach").unwrap_or_else(|error| {
                    problem = Some(error);
                    Counter {
                        count,
                        shown: Handle::new(),
                    }
                })
            })?;
            match problem {
                Some(error) => Err(error),
                None => Ok(counter.on_close(|| Some(Msg::Detach(COUNTER_PAGE)))),
            }
        });
        let tabs = self.tabs.get();
        tabs.add_layout_page("Counter", column().child(counter.fill(1)))?;
        tabs.select(COUNTER_PAGE);
        Ok(())
    }

    fn detach(&mut self, ui: &Ui<Msg>) {
        self.tabs.get().remove_page(COUNTER_PAGE);
        let count = Rc::clone(&self.count);
        let spec = PlatformSpec::new("Counter").size(Dip(300.0), Dip(200.0));
        self.window = ui
            .open_window(spec, |ui| {
                Counter::build(ui, count, "Attach").expect("the counter's widgets")
            })
            .ok();
    }
}

impl App for Host {
    type Msg = Msg;

    fn update(&mut self, msg: Msg, ui: &mut Ui<Msg>) {
        match msg {
            Msg::Detach(COUNTER_PAGE) => self.detach(ui),
            // The page that explains stays.
            Msg::Detach(_) => {}
            Msg::Tick => {
                if self.window.take_if(|window| !window.is_open()).is_some() {
                    self.attach().expect("the counter's page");
                }
            }
        }
    }
}

fn main() -> Result<()> {
    xui::app("An app in a tab").size(480, 320).run(|ui| {
        let pages = Handle::new();
        let about = label("Drag the tab “Counter” out of the strip.");
        ui.root(
            column().child(
                tabs()
                    .page("About", column().padding(16).child(about))
                    .on_pull(Msg::Detach)
                    .bind(&pages)
                    .fill(1),
            ),
        )?;
        ui.every(100, Msg::Tick);
        let host = Host {
            tabs: pages,
            count: Rc::default(),
            window: None,
        };
        host.attach()?;
        Ok(host)
    })
}
