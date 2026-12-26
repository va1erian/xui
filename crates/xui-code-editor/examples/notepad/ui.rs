#![forbid(unsafe_code)]

//! Builds the notepad's widget tree: a menu bar, the find bar, the editor and a
//! status bar, laid out with `xui_core::arrange` so the window resizes cleanly.

use std::cell::Cell;
use std::rc::Rc;

use xui_code_editor::{Editor, FontConfig, Options};
use xui_core::Dip;
use xui_core::app::Ui;
use xui_core::arrange::{
    Build, Handle, Layout, LayoutExt, build as build_with, button, checkbox, column, edit, label,
    menu_bar, row, status_bar,
};
use xui_core::backend::Result;
use xui_core::geometry::Rect;
use xui_core::widget::{Dialog, FileDialog, Menu, MenuId};

use crate::app::{FindBar, Msg, Notepad};

/// The menu bar's design height.
const MENU_HEIGHT: Dip = Dip(30.0);
/// The find bar's design height.
const FIND_HEIGHT: Dip = Dip(34.0);

// File menu commands.
const NEW: MenuId = MenuId::new(1);
const OPEN: MenuId = MenuId::new(2);
const SAVE: MenuId = MenuId::new(3);
const SAVE_AS: MenuId = MenuId::new(4);
const QUIT: MenuId = MenuId::new(5);
// Edit menu commands.
const UNDO: MenuId = MenuId::new(11);
const REDO: MenuId = MenuId::new(12);
const CUT: MenuId = MenuId::new(13);
const COPY: MenuId = MenuId::new(14);
const PASTE: MenuId = MenuId::new(15);
const SELECT_ALL: MenuId = MenuId::new(16);
const FIND: MenuId = MenuId::new(17);
const REPLACE: MenuId = MenuId::new(18);

/// Maps a chosen menu command to a message.
fn menu_msg(id: MenuId) -> Option<Msg> {
    Some(match id {
        NEW => Msg::New,
        OPEN => Msg::Open,
        SAVE => Msg::Save,
        SAVE_AS => Msg::SaveAs,
        QUIT => Msg::Quit,
        UNDO => Msg::Undo,
        REDO => Msg::Redo,
        CUT => Msg::Cut,
        COPY => Msg::Copy,
        PASTE => Msg::Paste,
        SELECT_ALL => Msg::SelectAll,
        FIND => Msg::Find,
        REPLACE => Msg::Replace,
        _ => return None,
    })
}

/// Builds the app's widgets and mounts the layout.
pub fn build(ui: &Ui<Msg>) -> Result<Notepad> {
    let editor_pane = Handle::new();
    let find_bar = FindBar::default();
    let status = Handle::new();

    let confirm = Dialog::confirm(
        ui,
        "Discard unsaved changes?",
        "This document has unsaved changes. Discard them?",
    )?
    .on_action(dialog_msg);
    let message = Dialog::message(ui, "Error", "")?.on_action(dialog_msg);

    let dialog_open = Rc::new(Cell::new(false));
    let find_open = Rc::new(Cell::new(false));

    let open_dialog = FileDialog::open_file(ui, "Open")?
        .require_existing(true)
        .on_accept(|path| Some(Msg::OpenChosen(path)))
        .on_cancel(refocus(&editor_pane, &dialog_open));
    let save_dialog = FileDialog::save_file(ui, "Save As")?
        .filter("Text files", &["txt", "md", "rs"])
        .filter("All files", &[])
        .on_accept(|path| Some(Msg::SaveChosen(path)))
        .on_cancel(refocus(&editor_pane, &dialog_open));
    ui.on_close(|| Some(Msg::CloseRequested));
    {
        let dialog_open = Rc::clone(&dialog_open);
        let find_open = Rc::clone(&find_open);
        ui.on_key(move |key, modifiers| {
            crate::shortcuts::shortcut(key, modifiers, &dialog_open, &find_open)
        });
    }

    ui.root(column().children((
        menus().height(MENU_HEIGHT),
        find_row(&find_bar).fixed(FIND_HEIGHT),
        build_with(editor).bind(&editor_pane).fill(1),
        status_bar(&["Ln 1, Col 1", "Sel 0", "LF", "Saved"]).bind(&status),
    )))?;
    find_bar.set_visible(ui, false);
    let symbol_menu = crate::commands::build_symbol_menu(ui);

    let editor = editor_pane.get();
    editor.focus();

    Ok(Notepad {
        editor,
        document: xui_code_editor::Document::untitled(),
        breakpoints: Vec::new(),
        search: Default::default(),
        find_bar,
        status,
        open_dialog,
        save_dialog,
        confirm,
        message,
        symbol_menu,
        menu_symbol: None,
        pending: crate::app::Pending::None,
        dialog_open,
        find_open,
    })
}

/// Creates the editor: a monospace grid, since the default UI font is
/// proportional and would space the glyphs apart.
fn editor(ui: &Ui<Msg>) -> Result<Editor<Msg>> {
    let options = Options {
        font: FontConfig {
            family: Some("monospace".to_owned()),
            ..FontConfig::default()
        },
        ..Options::default()
    };
    Ok(Editor::with_options(ui, Rect::default(), options)?
        .on_change(|_text| Some(Msg::Edited))
        .on_gutter_click(|line| Some(Msg::ToggleBreakpoint(line)))
        .on_symbol_ctrl_click(|symbol| Some(Msg::GoToFirstUse(symbol)))
        .on_symbol_right_click(|symbol, at| Some(Msg::SymbolMenu(symbol, at))))
}

/// The File and Edit menu bar.
fn menus() -> Build<Menu<Msg>, Msg> {
    menu_bar(|bar| {
        bar.submenu(MenuId::new(100), "&File", |file| {
            file.item(NEW, "&New");
            file.item(OPEN, "&Open...");
            file.separator();
            file.item(SAVE, "&Save");
            file.item(SAVE_AS, "Save &As...");
            file.separator();
            file.item(QUIT, "&Quit");
        });
        bar.submenu(MenuId::new(200), "&Edit", |edit| {
            edit.item(UNDO, "&Undo");
            edit.item(REDO, "&Redo");
            edit.separator();
            edit.item(CUT, "Cu&t");
            edit.item(COPY, "&Copy");
            edit.item(PASTE, "&Paste");
            edit.item(SELECT_ALL, "Select &All");
            edit.separator();
            edit.item(FIND, "&Find...");
            edit.item(REPLACE, "&Replace...");
        });
    })
    // Not every id is a command (the submenus have ids too), so the mapping is
    // partial and goes through the widget's own `on_select`.
    .then(|menu| menu.on_select(menu_msg))
}

/// The find/replace bar's widgets, wired to their messages and bound to
/// `bar`'s handles.
fn find_row(bar: &FindBar) -> Layout<Msg> {
    let [next, prev, replace, replace_all] = &bar.buttons;
    row().gap(4).children((
        edit()
            .placeholder("Find")
            .on_change(Msg::QueryChanged)
            .bind(&bar.query),
        edit().placeholder("Replace").bind(&bar.replacement),
        button("Next").on_click(Msg::FindNext).bind(next),
        button("Previous").on_click(Msg::FindPrevious).bind(prev),
        button("Replace")
            .on_click(Msg::ReplaceCurrent)
            .bind(replace),
        button("Replace all")
            .on_click(Msg::ReplaceAll)
            .bind(replace_all),
        checkbox("Regex")
            .on_toggle(Msg::RegexToggled)
            .bind(&bar.regex),
        checkbox("Match case")
            .on_toggle(Msg::CaseToggled)
            .bind(&bar.case),
        label("").bind(&bar.status),
    ))
}

/// A file dialog's cancel handler: it closes the dialog state and gives the
/// editor its focus back.
fn refocus(
    editor: &Handle<Editor<Msg>>,
    dialog_open: &Rc<Cell<bool>>,
) -> impl Fn() -> Option<Msg> + 'static {
    let editor = editor.clone();
    let dialog_open = Rc::clone(dialog_open);
    move || {
        dialog_open.set(false);
        editor.get().focus();
        None
    }
}

/// Maps a dialog dismissal to a message.
fn dialog_msg(action: xui_core::widget::DialogAction) -> Option<Msg> {
    Some(Msg::Dialog(action))
}
