#![forbid(unsafe_code)]

//! What a click on a symbol does: going to its first use, and the context menu
//! that offers that or a search for it.

use xui_code_editor::Symbol;
use xui_core::app::Ui;
use xui_core::geometry::Point;
use xui_core::widget::{HasText, Menu, MenuId};

use crate::app::{Msg, Notepad};

// Symbol menu commands.
const FIRST_USE: MenuId = MenuId::new(21);
const FIND_SYMBOL: MenuId = MenuId::new(22);

/// Builds the context menu a right-clicked symbol opens.
pub fn build_symbol_menu(ui: &Ui<Msg>) -> Menu<Msg> {
    Menu::context(ui)
        .build(|menu| {
            menu.item(FIRST_USE, "Go to &first use");
            menu.item(FIND_SYMBOL, "&Find");
        })
        .on_select(menu_msg)
}

/// Maps a chosen symbol menu command to a message.
fn menu_msg(id: MenuId) -> Option<Msg> {
    match id {
        FIRST_USE => Some(Msg::MenuFirstUse),
        FIND_SYMBOL => Some(Msg::MenuFind),
        _ => None,
    }
}

/// Selects the first whole-word occurrence of `symbol`, a stand-in for "go to
/// definition" that knows no language.
pub fn go_to_first_use(app: &mut Notepad, ui: &mut Ui<Msg>, symbol: &Symbol) {
    if app.dialog_open.get() {
        return;
    }
    let Some((start, end)) = first_use(&app.editor.text(), &symbol.text) else {
        return;
    };
    app.editor.select(start, end);
    app.editor.focus();
    super::refresh(app, ui);
    if app.find_open.get() {
        super::find_refresh(app, ui);
    }
}

/// Remembers `symbol` and opens its menu at the node-local point `at`.
pub fn symbol_menu(app: &mut Notepad, ui: &mut Ui<Msg>, symbol: Symbol, at: Point) {
    if app.dialog_open.get() {
        return;
    }
    app.menu_symbol = Some(symbol);
    let editor = ui.window_bounds(app.editor.id());
    app.symbol_menu
        .show_context(editor.left + at.x, editor.top + at.y);
}

/// "Go to first use" for the menu's symbol.
pub fn menu_first_use(app: &mut Notepad, ui: &mut Ui<Msg>) {
    if let Some(symbol) = app.menu_symbol.clone() {
        go_to_first_use(app, ui, &symbol);
    }
}

/// "Find" for the menu's symbol: opens the find bar with it as a literal query.
pub fn menu_find(app: &mut Notepad, ui: &mut Ui<Msg>) {
    if app.dialog_open.get() {
        return;
    }
    let Some(symbol) = app.menu_symbol.clone() else {
        return;
    };
    app.search.query_text.clone_from(&symbol.text);
    app.search.regex = false;
    app.find_bar.regex.get().set_checked(false);
    app.find_bar.query.get().set_text(&symbol.text);
    super::show_find(app, ui);
}

/// The char range of the first whole word in `text` equal to `name`, where a
/// word is what the editor takes for one: letters, digits and underscores.
fn first_use(text: &str, name: &str) -> Option<(usize, usize)> {
    // Every separator is one char, so the offsets add up.
    let mut start = 0;
    for word in text.split(|c: char| !c.is_alphanumeric() && c != '_') {
        let end = start + word.chars().count();
        if word == name {
            return Some((start, end));
        }
        start = end + 1;
    }
    None
}
