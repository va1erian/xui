#![forbid(unsafe_code)]

//! What an app plugs into the editor: highlighter, completer and clipboard.

use std::rc::Rc;

use crate::completing;
use crate::completion::Completer;
use crate::lexer::Highlighter;
use crate::platform::Clipboard;

use super::Editor;

impl<M: 'static> Editor<M> {
    /// Replaces the highlighter, re-lexing the whole buffer with it.
    ///
    /// [`Editor::new`] starts with [`PlainText`](crate::PlainText); pass a
    /// language highlighter here to colour the text.
    pub fn with_highlighter(self, highlighter: impl Highlighter + 'static) -> Editor<M> {
        self.set_highlighter(highlighter);
        self
    }

    /// Supplies the completions the popup offers.
    ///
    /// [`Editor::new`] has no completer, so nothing completes. With one, the
    /// popup opens on Ctrl+Space, after a second identifier character, and
    /// after `.` or `::`; see [`Completer`]. The completer runs inside the
    /// editor's event handling, so it must not call back into this editor.
    pub fn with_completer(self, completer: impl Completer + 'static) -> Editor<M> {
        self.set_completer(completer);
        self
    }

    /// Replaces the completer on a live editor, closing any open popup.
    pub fn set_completer(&self, completer: impl Completer + 'static) {
        {
            let mut state = self.state.borrow_mut();
            state.completion = None;
            state.completer = Some(Rc::new(completer));
        }
        self.control.invalidate();
    }

    /// Removes the completer, closing any open popup.
    pub fn clear_completer(&self) {
        {
            let mut state = self.state.borrow_mut();
            state.completion = None;
            state.completer = None;
        }
        self.control.invalidate();
    }

    /// Whether the completion popup is open.
    pub fn is_completing(&self) -> bool {
        self.state.borrow().completion.is_some()
    }

    /// Asks the completer for candidates at the caret and opens the popup, as
    /// Ctrl+Space does. Returns whether a popup is open afterwards: it is not
    /// without a completer, with a selection, or when nothing matches.
    pub fn trigger_completion(&self) -> bool {
        let opened = completing::trigger(&mut self.state.borrow_mut());
        self.control.invalidate();
        opened
    }

    /// Closes the completion popup, if open.
    pub fn close_completion(&self) {
        if completing::close(&mut self.state.borrow_mut()) {
            self.control.invalidate();
        }
    }

    /// Replaces the clipboard the editor copies, cuts and pastes through.
    ///
    /// [`Editor::new`] uses [`platform::clipboard`](crate::platform::clipboard):
    /// the window's portable clipboard (`Ui::clipboard_text`). An app that
    /// wants another store implements [`Clipboard`](crate::Clipboard) and
    /// passes it here.
    pub fn with_clipboard(self, clipboard: impl Clipboard + 'static) -> Editor<M> {
        self.set_clipboard(clipboard);
        self
    }

    /// Replaces the clipboard on a live editor, like
    /// [`Editor::with_clipboard`] for an editor that is already built.
    pub fn set_clipboard(&self, clipboard: impl Clipboard + 'static) {
        self.state.borrow_mut().clipboard = Box::new(clipboard);
    }

    /// Replaces the highlighter on a live editor, re-lexing the whole buffer.
    pub fn set_highlighter(&self, highlighter: impl Highlighter + 'static) {
        {
            let mut state = self.state.borrow_mut();
            let state = &mut *state;
            state.set_highlighter(Box::new(highlighter));
        }
        self.control.invalidate();
    }
}
