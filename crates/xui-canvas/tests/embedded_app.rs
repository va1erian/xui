//! An app embedded in a page of tabs, driven through real hit-testing: its
//! menu opens where its bar is drawn, and its page moves to another tab.

use std::cell::RefCell;
use std::rc::Rc;

use xui_canvas::snapshot::{Snapshot, render_with};
use xui_core::app::{App, Embedded, Ui};
use xui_core::arrange::{Handle, LayoutExt, build, button, column, label, menu_bar, tabs};
use xui_core::backend::{Event, Result};
use xui_core::image::Image;
use xui_core::message::{Key, Modifiers};
use xui_core::widget::{MenuId, Tabs};
use xui_core::{Dip, Theme};

type Log = Rc<RefCell<Vec<&'static str>>>;

/// An app that writes down what it is told.
struct Writer(Log);

impl App for Writer {
    type Msg = &'static str;

    fn update(&mut self, msg: &'static str, ui: &mut Ui<&'static str>) {
        self.0.borrow_mut().push(msg);
        if msg == "guest: close" {
            ui.close();
        }
    }
}

type Guest = Embedded<&'static str, &'static str>;

fn guest(ui: &Ui<&'static str>, log: Log) -> Result<Guest> {
    let guest = ui.embed(move |ui: &mut Ui<&'static str>| {
        let menu = menu_bar(|bar| {
            bar.submenu(MenuId::new(1), "&File", |menu| {
                menu.item(MenuId::new(2), "Open");
                menu.item(MenuId::new(3), "Close");
            });
        })
        .then(|menu| {
            menu.on_select(|id| {
                Some(if id == MenuId::new(3) {
                    "guest: close"
                } else {
                    "guest: open"
                })
            })
        });
        ui.root(column().children((
            menu.height(28),
            button("In the guest").on_click("guest: pressed").height(30),
        )))
        .unwrap();
        ui.on_key(|key, _| (key == Key::S).then_some("guest: save"));
        Writer(log)
    })?;
    Ok(guest.on_close(|| Some("host: closed")))
}

/// Runs `script` in a window with a page of text and a page with the guest.
fn session(
    theme: Theme,
    script: impl FnOnce(&xui_canvas::snapshot::Stage<'_, &'static str>, &Tabs<&'static str>) + 'static,
) -> (Image, Vec<&'static str>) {
    let log: Log = Rc::default();
    let (host, inner) = (Rc::clone(&log), Rc::clone(&log));
    let pages: Handle<Tabs<&'static str>> = Handle::new();
    let shown = pages.clone();
    let image = render_with(
        Snapshot::new(Dip(320.0), Dip(200.0)).theme(theme),
        move |ui| {
            let app = build(move |ui: &Ui<&'static str>| guest(ui, inner));
            let content = tabs()
                .page("Text", column().child(label("some text")))
                .page("Guest", column().child(app.fill(1)))
                .bind(&pages);
            ui.root(column().children((label("host").fixed(40.0), content.fill(1))))?;
            ui.on_key(|key, _| (key == Key::S || key == Key::O).then_some("host: key"));
            Ok(Writer(host))
        },
        move |stage| script(stage, &shown.get()),
    )
    .unwrap();
    let log = log.borrow().clone();
    (image, log)
}

fn key(key: Key) -> Event {
    Event::KeyDown {
        key,
        modifiers: Modifiers::NONE,
        repeat: 1,
        system: false,
    }
}

#[test]
fn the_menu_and_the_buttons_of_an_embedded_app_work_in_a_tab() {
    for theme in [Theme::light(), Theme::dark()] {
        let (image, log) = session(theme, |stage, tabs| {
            tabs.select(1);
            stage.ui().relayout();
            // Below the host's label, the tab strip and the guest's menu bar.
            stage.click(100, 40 + 32 + 28 + 15);
            stage.inject(key(Key::S));
            stage.inject(key(Key::O));
            stage.click(20, 40 + 32 + 14);
        });
        assert_eq!(log, ["guest: pressed", "guest: save", "host: key"]);
        // The open menu hangs below the guest's bar, over its button.
        let below = image.pixel(30, 40 + 32 + 28 + 40);
        assert_ne!(below, image.pixel(300, 190), "the menu is there");
    }
}

#[test]
fn an_embedded_app_closes_from_its_own_menu() {
    let (_, log) = session(Theme::light(), |stage, tabs| {
        tabs.select(1);
        stage.ui().relayout();
        stage.click(20, 40 + 32 + 14);
        stage.inject(key(Key::DOWN));
        stage.inject(key(Key::DOWN));
        stage.inject(key(Key::RETURN));
    });
    assert_eq!(log, ["guest: close", "host: closed"]);
}
