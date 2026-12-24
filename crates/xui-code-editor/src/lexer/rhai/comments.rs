#![forbid(unsafe_code)]

//! Line and block comments.

use super::{Lexer, Mode, TokenClass};

impl Lexer<'_> {
    /// A `//` or `///` comment, to the end of the line.
    pub(super) fn line_comment(&mut self) {
        let start = self.pos;
        let doc = self.at(start + 2) == Some('/') && self.at(start + 3) != Some('/');
        let class = if doc {
            TokenClass::DocComment
        } else {
            TokenClass::Comment
        };
        self.push(class, start, self.len());
        self.pos = self.len();
    }

    /// The start of a `/* ... */` comment.
    pub(super) fn block_comment_start(&mut self) {
        let start = self.pos;
        let doc = self.at(start + 2) == Some('*') && self.at(start + 3) != Some('*');
        self.block_comment_body(start, start + 2, 1, doc);
    }

    /// Scans a block comment body from `i` at nesting `level`.
    ///
    /// `token_start` is where the token being built begins; it is `0` when
    /// the comment was already open at the start of the line.
    pub(super) fn block_comment_body(
        &mut self,
        token_start: usize,
        mut i: usize,
        mut level: usize,
        doc: bool,
    ) {
        let class = if doc {
            TokenClass::DocComment
        } else {
            TokenClass::Comment
        };
        while i < self.len() {
            match (self.chars[i], self.at(i + 1)) {
                ('/', Some('*')) => {
                    level += 1;
                    i += 2;
                }
                ('*', Some('/')) => {
                    level -= 1;
                    i += 2;
                    if level == 0 {
                        self.push(class, token_start, i);
                        self.mode = Mode::Code;
                        self.pos = i;
                        return;
                    }
                }
                _ => i += 1,
            }
        }
        self.push(class, token_start, self.len());
        self.mode = Mode::BlockComment { level, doc };
        self.pos = self.len();
    }
}
