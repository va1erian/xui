#![forbid(unsafe_code)]

//! Telling the app about clicks on a symbol.

use std::cell::RefCell;

use xui_core::geometry::Point;

use crate::events::{Gesture, SymbolPress};
use crate::state::EditorState;
use crate::symbol::Symbol;

use super::Editor;

/// Maps a Ctrl+clicked symbol to an optional app message.
type CtrlClickMapper<M> = Box<dyn Fn(Symbol) -> Option<M>>;

/// Maps a right-clicked symbol and the pointer to an optional app message.
type RightClickMapper<M> = Box<dyn Fn(Symbol, Point) -> Option<M>>;

/// The app's symbol mappers.
pub(super) struct SymbolMappers<M> {
    ctrl_click: RefCell<Option<CtrlClickMapper<M>>>,
    right_click: RefCell<Option<RightClickMapper<M>>>,
}

impl<M> SymbolMappers<M> {
    pub(super) fn new() -> SymbolMappers<M> {
        SymbolMappers {
            ctrl_click: RefCell::new(None),
            right_click: RefCell::new(None),
        }
    }

    /// Calls the mapper `press` is for. The state is not borrowed during the
    /// call, so the mapper may use the editor.
    pub(super) fn raise(&self, state: &RefCell<EditorState>, press: SymbolPress) -> Option<M> {
        let symbol = Symbol::read(&state.borrow().buffer, press.start, press.end);
        match press.gesture {
            Gesture::CtrlClick => self.ctrl_click.borrow().as_ref()?(symbol),
            Gesture::RightClick => self.right_click.borrow().as_ref()?(symbol, press.position),
        }
    }
}

impl<M: 'static> Editor<M> {
    /// Maps a Ctrl+click on a [`Symbol`] to the app's message, for example to
    /// go to its definition.
    ///
    /// With a mapper set, such a press focuses the editor but leaves the caret
    /// and selection alone, and each press of a double click counts. A
    /// Ctrl+click anywhere else, or with Shift or Alt held too, stays an
    /// ordinary click, as every Ctrl+click is without a mapper.
    ///
    /// While Ctrl is held, the symbol under the pointer is underlined and the
    /// pointer is a hand. Without the focus the editor does not see the key, so
    /// the underline then changes with the next mouse move.
    ///
    /// The closure may call back into this editor, for instance
    /// [`Editor::goto`].
    pub fn on_symbol_ctrl_click(self, mapper: impl Fn(Symbol) -> Option<M> + 'static) -> Editor<M> {
        self.state.borrow_mut().symbol_ctrl_clicks = true;
        *self.symbols.ctrl_click.borrow_mut() = Some(Box::new(mapper));
        self
    }

    /// Maps a right click on a [`Symbol`] to the app's message, for example to
    /// open a context menu. The pointer position is in node-local device
    /// pixels, so the app can anchor its menu there.
    ///
    /// With a mapper set, a right press focuses the editor but leaves the caret
    /// and selection alone, and each press of a double click counts; off a
    /// symbol it reports nothing. The press closes the completion popup unless
    /// it lands on it. Without a mapper, the editor ignores right presses.
    ///
    /// The closure may call back into this editor, for instance
    /// [`Editor::select`].
    pub fn on_symbol_right_click(
        self,
        mapper: impl Fn(Symbol, Point) -> Option<M> + 'static,
    ) -> Editor<M> {
        self.state.borrow_mut().symbol_right_clicks = true;
        *self.symbols.right_click.borrow_mut() = Some(Box::new(mapper));
        self
    }
}
