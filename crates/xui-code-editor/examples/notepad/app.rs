#![forbid(unsafe_code)]

//! The notepad app's state, message type and update dispatcher.
//!
//! `update` is deliberately thin: it maps each [`Msg`] to a `commands::*`
//! function, which owns the behaviour. Widgets map their events to `Msg` through
//! closures fixed at construction, so there are no numeric control ids.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;

use xui_code_editor::{Document, Editor, SearchState, Symbol};
use xui_core::app::Ui;
use xui_core::arrange::Handle;
use xui_core::geometry::Point;
use xui_core::widget::{
    Button, CheckBox, Dialog, DialogAction, Edit, FileDialog, Label, Menu, StatusBar,
};

use crate::commands;

/// The app's message: one variant per user intent.
#[derive(Clone)]
pub enum Msg {
    /// A menu command or shortcut asked for a new document.
    New,
    /// Open a path (after any discard confirmation).
    Open,
    /// Save the current document.
    Save,
    /// Prompt for a path and save there.
    SaveAs,
    /// Quit the app.
    Quit,
    /// The window's close button was pressed.
    CloseRequested,
    /// Menu/command editing commands the editor handles via its own keys too,
    /// mapped here for the Cmd key on macOS.
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    /// Show the find bar.
    Find,
    /// Show the find bar for replace.
    Replace,
    /// Select the next match.
    FindNext,
    /// Select the previous match.
    FindPrevious,
    /// Replace the current match, or advance when it is not one.
    ReplaceCurrent,
    /// Replace every match as one undo step.
    ReplaceAll,
    /// The query field changed.
    QueryChanged(String),
    /// The Regex check box changed.
    RegexToggled(bool),
    /// The Match case check box changed.
    CaseToggled(bool),
    /// Hide the find bar.
    CloseFind,
    /// A dialog was dismissed.
    Dialog(DialogAction),
    /// The Open picker returned a path.
    OpenChosen(PathBuf),
    /// The Save As picker returned a path.
    SaveChosen(PathBuf),
    /// The editor's text changed.
    Edited,
    /// The gutter of this zero-based line was clicked.
    ToggleBreakpoint(usize),
    /// A symbol was Ctrl+clicked: select its first use.
    GoToFirstUse(Symbol),
    /// A symbol was right-clicked at this node-local point: open its menu.
    SymbolMenu(Symbol, Point),
    /// "Go to first use" was chosen in the symbol menu.
    MenuFirstUse,
    /// "Find" was chosen in the symbol menu.
    MenuFind,
    /// Refresh the status bar (a caret move with no text change).
    RefreshStatus,
    /// The smoke-test timer fired.
    Autoclose,
}

/// What to do once a discard confirmation is accepted.
pub enum After {
    /// Start a new document.
    New,
    /// Open the path prompt.
    Open,
    /// Quit.
    Quit,
}

/// What the app is waiting for from a dialog.
pub enum Pending {
    /// Nothing.
    None,
    /// Confirmation to discard unsaved changes before `After`.
    DiscardThen(After),
}

/// The find/replace bar's widgets. They are hidden together and shown after
/// Find/Replace.
#[derive(Default)]
pub struct FindBar {
    /// The query field.
    pub query: Handle<Edit<Msg>>,
    /// The replacement field.
    pub replacement: Handle<Edit<Msg>>,
    /// The "3 of 17" or error label.
    pub status: Handle<Label<Msg>>,
    /// The Regex check box.
    pub regex: Handle<CheckBox<Msg>>,
    /// The Match case check box.
    pub case: Handle<CheckBox<Msg>>,
    /// Next, Previous, Replace and Replace all buttons.
    pub buttons: [Handle<Button<Msg>>; 4],
}

impl FindBar {
    /// Shows or hides the whole bar; a mounted layout re-flows.
    pub fn set_visible(&self, ui: &Ui<Msg>, visible: bool) {
        let fields = [
            self.query.get().id(),
            self.replacement.get().id(),
            self.status.get().id(),
            self.regex.get().id(),
            self.case.get().id(),
        ];
        let buttons = self.buttons.iter().map(|button| button.get().id());
        for id in fields.into_iter().chain(buttons) {
            ui.set_visible(id, visible);
        }
    }

    /// The replacement text as typed.
    pub fn replacement_text(&self) -> String {
        use xui_core::widget::HasText;
        self.replacement.get().text()
    }
}

/// The notepad application.
pub struct Notepad {
    /// The editing widget.
    pub editor: Rc<Editor<Msg>>,
    /// The file the buffer belongs to.
    pub document: Document,
    /// The zero-based lines marked with a breakpoint. They are a demonstration
    /// of gutter clicks, so they stay on their line numbers as the text moves.
    pub breakpoints: Vec<usize>,
    /// The find/replace session.
    pub search: SearchState,
    /// The find/replace bar.
    pub find_bar: FindBar,
    /// The status bar.
    pub status: Handle<StatusBar<Msg>>,
    /// The portable file picker for opening a file.
    pub open_dialog: FileDialog<Msg>,
    /// The portable file picker for Save As.
    pub save_dialog: FileDialog<Msg>,
    /// The discard confirmation.
    pub confirm: Dialog<Msg>,
    /// The error message dialog.
    pub message: Dialog<Msg>,
    /// The context menu of a right-clicked symbol.
    pub symbol_menu: Menu<Msg>,
    /// The symbol that menu was opened for.
    pub menu_symbol: Option<Symbol>,
    /// What the open dialog is for.
    pub pending: Pending,
    /// Whether any dialog is open, so shortcut keys leave it alone.
    pub dialog_open: Rc<Cell<bool>>,
    /// Whether the find bar is open, so Escape closes it.
    pub find_open: Rc<Cell<bool>>,
}

impl xui_core::app::App for Notepad {
    type Msg = Msg;

    fn update(&mut self, msg: Msg, ui: &mut Ui<Msg>) {
        match msg {
            Msg::New => commands::new_document(self, ui),
            Msg::Open => commands::open(self, ui),
            Msg::Save => commands::save(self, ui),
            Msg::SaveAs => commands::save_as_prompt(self, ui),
            Msg::Quit | Msg::CloseRequested => commands::quit(self, ui),
            Msg::Undo => commands::undo(self, ui),
            Msg::Redo => commands::redo(self, ui),
            Msg::Cut => commands::cut(self, ui),
            Msg::Copy => commands::copy(self, ui),
            Msg::Paste => commands::paste(self, ui),
            Msg::SelectAll => commands::select_all(self, ui),
            Msg::Find => commands::show_find(self, ui),
            Msg::Replace => commands::show_find(self, ui),
            Msg::FindNext => commands::find_step(self, ui, true),
            Msg::FindPrevious => commands::find_step(self, ui, false),
            Msg::ReplaceCurrent => commands::replace_current(self, ui),
            Msg::ReplaceAll => commands::replace_all(self, ui),
            Msg::QueryChanged(text) => {
                self.search.query_text = text;
                commands::find_refresh(self, ui);
            }
            Msg::RegexToggled(regex) => {
                self.search.regex = regex;
                commands::find_refresh(self, ui);
            }
            Msg::CaseToggled(case_sensitive) => {
                self.search.case_sensitive = case_sensitive;
                commands::find_refresh(self, ui);
            }
            Msg::CloseFind => commands::close_find(self, ui),
            Msg::Dialog(action) => commands::dialog_action(self, ui, action),
            Msg::OpenChosen(path) => commands::open_chosen(self, ui, path),
            Msg::SaveChosen(path) => commands::save_chosen(self, ui, path),
            Msg::Edited => commands::edited(self, ui),
            Msg::ToggleBreakpoint(line) => commands::toggle_breakpoint(self, line),
            Msg::GoToFirstUse(symbol) => commands::go_to_first_use(self, ui, &symbol),
            Msg::SymbolMenu(symbol, at) => commands::symbol_menu(self, ui, symbol, at),
            Msg::MenuFirstUse => commands::menu_first_use(self, ui),
            Msg::MenuFind => commands::menu_find(self, ui),
            Msg::RefreshStatus => commands::refresh(self, ui),
            Msg::Autoclose => ui.quit(),
        }
    }
}
