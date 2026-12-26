#![forbid(unsafe_code)]

//! The [`Symbol`] a click landed on.

use crate::buffer::Buffer;

/// An identifier in the text: a run of letters, digits and underscores that
/// does not start with a digit.
///
/// The editor does not know the language, so a keyword or a word inside a
/// comment or a string is a symbol too; the app decides what it means.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Symbol {
    /// The identifier.
    pub text: String,
    /// The char offset it starts at, as [`Editor::select`](crate::Editor::select)
    /// counts.
    pub start: usize,
    /// The char offset just past it.
    pub end: usize,
    /// The zero-based line it is on.
    pub line: usize,
    /// The zero-based column it starts at, in chars, as
    /// [`Editor::goto`](crate::Editor::goto) counts.
    pub col: usize,
}

impl Symbol {
    /// The symbol at the char range `start..end` of `buffer`.
    pub(crate) fn read(buffer: &Buffer, start: usize, end: usize) -> Symbol {
        let line = buffer.line_of_char(start);
        Symbol {
            text: buffer.slice(start..end),
            start,
            end,
            line,
            col: start - buffer.line_start(line),
        }
    }
}
