#![forbid(unsafe_code)]

//! A reusable code-editor widget for [xui](https://github.com/va1erian/xui).
//!
//! It is one `xui_core` `Custom` node with a painter and an event mapper, built
//! over pure modules: a `ropey`-backed text buffer with transactional undo, a
//! monospace-grid view, selection and scrolling, find/replace, diagnostics and
//! syntax highlighting. Nothing here needs a C++ toolchain, and the clipboard is the
//! backend's portable one, so it also runs on small xui targets.
//!
//! Highlighting is pluggable: the editor holds a [`Highlighter`] behind a box,
//! so it is not generic over the language. [`PlainText`] is the default and
//! emits no tokens; the hand-written, line-incremental Rhai lexer is available
//! as `RhaiHighlighter` with the `rhai-syntax` feature. Bracket matching works
//! with any highlighter (a plain-text cache treats every bracket as code).
//!
//! # Embedding
//!
//! ```no_run
//! # use xui_core::app::Ui;
//! # use xui_core::geometry::Rect;
//! # use xui_code_editor::Editor;
//! # fn build<M: 'static>(ui: &Ui<M>) -> xui_core::backend::Result<()> {
//! let editor = Editor::new(ui, Rect::new(0, 0, 640, 400))?
//!     .on_change(|text| {
//!         // Return `Some(message)` to raise an app message, or `None`.
//!         let _ = text;
//!         None
//!     });
//! editor.set_text("fn main() {\n}\n");
//! # Ok(())
//! # }
//! ```
//!
//! # Gutter clicks
//!
//! [`Editor::on_gutter_click`] maps a press on the line-number gutter to the
//! line it is on, so an app can toggle a breakpoint and show it with a
//! [`MarkerKind::Breakpoint`] marker through [`Editor::set_markers`].
//!
//! # Symbol clicks
//!
//! [`Editor::on_symbol_ctrl_click`] and [`Editor::on_symbol_right_click`] map a
//! click on an identifier to the [`Symbol`] under the pointer, so an app can go
//! to a definition or open a context menu. With the first set, the symbol under
//! the pointer is underlined while Ctrl is held.
//!
//! # Completion
//!
//! The editor has a language-agnostic completion popup; the host supplies the
//! candidates through a [`Completer`]. It opens on Ctrl+Space, after the second
//! identifier character of a word, and after `.` or `::`, and filters as you
//! type (case-insensitive prefix first, then subsequence). Up/Down/PageUp/
//! PageDown move the selection (Up and Down wrap, the page keys stop at the
//! ends), Enter and Tab accept it as one undo step, a click accepts, the wheel
//! scrolls, and Escape, a caret leaving the word, losing focus or any other
//! edit closes it.
//!
//! ```no_run
//! # use xui_core::app::Ui;
//! # use xui_core::geometry::Rect;
//! # use xui_code_editor::{Completion, CompletionItem, CompletionKind, Editor};
//! # fn build<M: 'static>(ui: &Ui<M>) -> xui_core::backend::Result<Editor<M>> {
//! let editor = Editor::new(ui, Rect::new(0, 0, 640, 400))?.with_completer(
//!     |text: &str, caret: usize| {
//!         // The word being completed ends at the caret; `start` is a char offset.
//!         let start = text
//!             .chars()
//!             .take(caret)
//!             .collect::<Vec<_>>()
//!             .iter()
//!             .rposition(|c| !c.is_alphanumeric() && *c != '_')
//!             .map_or(0, |index| index + 1);
//!         Some(Completion {
//!             start,
//!             items: vec![CompletionItem::new("print", CompletionKind::Function)
//!                 .with_detail("fn(any)")],
//!         })
//!     },
//! );
//! # Ok(editor)
//! # }
//! ```
//!
//! # Features
//!
//! * `rhai-syntax`: the `RhaiHighlighter`. It is off by default, so a
//!   language-free editor carries no language rules.
//!
//! # Layout
//!
//! * [`buffer`] — the rope, line index and coalescing undo stack. No UI code.
//! * [`completion`] — the [`Completer`] seam and the popup's state machine.
//! * [`document`] — the file model: line endings, a UTF-8 BOM, atomic saves and
//!   the dirty state. No UI code.
//! * [`find`] — matching and replacement, plain or by regular expression.
//! * [`search`] — a find/replace session over [`find`], for a thin UI.
//! * [`lexer`] — the [`Highlighter`] trait, the incremental cache and the
//!   optional Rhai lexer.
//! * [`view`] — the caret, selection and scroll state and its navigation rules.
//! * `editor` — the [`Editor`] widget that ties them to a `Custom` node.
//! * `paint` — the monospace grid painter.
//! * [`platform`] — the [`Clipboard`] seam.
//!
//! # Limitations
//!
//! * A monospace grid only: proportional fonts do not line up.
//! * No word wrap.
//! * No IME or composition events, so it cannot enter CJK text.
//! * Columns are char counts, so wide CJK characters and emoji do not line up
//!   with the grid; the host should use a monospace font with predictable
//!   advances.

pub mod buffer;
mod completing;
pub mod completion;
pub mod document;
mod edit;
mod editor;
mod events;
pub mod find;
pub mod lexer;
pub mod markers;
mod metrics;
pub mod options;
mod paint;
mod place;
pub mod platform;
mod popup;
pub mod search;
mod state;
pub mod symbol;
mod text;
pub mod theme;
pub mod view;

pub use buffer::Buffer;
pub use completion::{Completer, Completion, CompletionItem, CompletionKind};
pub use document::{Document, DocumentError, LineEnding};
pub use editor::Editor;
pub use find::Query;
pub use lexer::{HighlightCache, Highlighter, LineState, PlainText, Token, TokenClass};
pub use markers::{Marker, MarkerKind};
pub use options::{FontConfig, Options};
pub use platform::Clipboard;
pub use search::SearchState;
pub use symbol::Symbol;
pub use theme::EditorTheme;
pub use view::View;

#[cfg(feature = "rhai-syntax")]
pub use lexer::RhaiHighlighter;
