#![forbid(unsafe_code)]

//! Character, quoted, raw and back-tick strings, with their interpolations.

use super::{Lexer, Mode, TokenClass};

impl Lexer<'_> {
    /// Scans a `"..."` string body from `i`, where `token_start` is the
    /// opening quote or the start of a continuation line.
    pub(super) fn double_string_body(&mut self, token_start: usize, mut i: usize) {
        let mut carry = false;
        while i < self.len() {
            match self.chars[i] {
                '\\' => {
                    if i + 1 < self.len() {
                        i += 2;
                    } else {
                        // A backslash at the end of the line continues it.
                        carry = true;
                        i += 1;
                    }
                }
                '"' => {
                    i += 1;
                    self.push(TokenClass::String, token_start, i);
                    self.mode = Mode::Code;
                    self.pos = i;
                    return;
                }
                _ => i += 1,
            }
        }
        self.push(TokenClass::String, token_start, self.len());
        self.mode = if carry {
            Mode::DoubleString
        } else {
            Mode::Code
        };
        self.pos = self.len();
    }

    /// Scans a `'x'` character literal.
    pub(super) fn char_literal(&mut self) {
        let start = self.pos;
        let mut i = start + 1;
        while i < self.len() {
            match self.chars[i] {
                '\\' => i += 2,
                '\'' => {
                    i += 1;
                    break;
                }
                _ => i += 1,
            }
        }
        let end = i.min(self.len());
        self.push(TokenClass::String, start, end);
        self.pos = end;
    }

    /// Whether the `#`s at the cursor are followed by the opening `"` of a
    /// raw string (a bare `##` is not one).
    pub(super) fn raw_string_opens(&self) -> bool {
        let mut j = self.pos;
        while self.at(j) == Some('#') {
            j += 1;
        }
        self.at(j) == Some('"')
    }

    /// The start of a `#"..."#` raw string.
    pub(super) fn raw_string_start(&mut self) {
        let start = self.pos;
        let mut j = start;
        while self.at(j) == Some('#') {
            j += 1;
        }
        // The caller checked `raw_string_opens`, so `j` is the quote and
        // `j - start` is the number of hashes.
        self.raw_string_body(start, j + 1, j - start);
    }

    /// Scans a raw string body from `i`, terminated by `"` plus `hashes` `#`.
    pub(super) fn raw_string_body(&mut self, token_start: usize, mut i: usize, hashes: usize) {
        while i < self.len() {
            if self.chars[i] == '"' {
                let end = i + 1 + hashes;
                if end <= self.len() && self.chars[i + 1..end].iter().all(|&c| c == '#') {
                    self.push(TokenClass::String, token_start, end);
                    self.mode = Mode::Code;
                    self.pos = end;
                    return;
                }
            }
            i += 1;
        }
        self.push(TokenClass::String, token_start, self.len());
        self.mode = Mode::RawString { hashes };
        self.pos = self.len();
    }

    /// Scans the text of a back-tick string from `i`.
    pub(super) fn backtick_body(&mut self, token_start: usize, mut i: usize) {
        while i < self.len() {
            match self.chars[i] {
                '\\' => i = (i + 2).min(self.len()),
                '`' => {
                    // A doubled back-tick is a literal back-tick.
                    if self.at(i + 1) == Some('`') {
                        i += 2;
                        continue;
                    }
                    i += 1;
                    self.push(TokenClass::String, token_start, i);
                    self.mode = Mode::Code;
                    self.pos = i;
                    return;
                }
                '$' if self.at(i + 1) == Some('{') => {
                    self.push(TokenClass::String, token_start, i);
                    self.interpolation_body(i, 1);
                    return;
                }
                _ => i += 1,
            }
        }
        self.push(TokenClass::String, token_start, self.len());
        self.mode = Mode::Backtick;
        self.pos = self.len();
    }

    /// Scans a `${ ... }` interpolation from `start` at brace `depth`.
    ///
    /// The whole segment, including the `$`, braces and expression, is one
    /// [`TokenClass::Interpolation`] token. When the matching `}` closes,
    /// lexing resumes inside the enclosing back-tick string.
    pub(super) fn interpolation_body(&mut self, start: usize, mut depth: usize) {
        let mut i = start;
        if self.at(i) == Some('$') {
            i += 1;
            if self.at(i) == Some('{') {
                i += 1;
            }
        }
        while i < self.len() {
            match self.chars[i] {
                '{' => {
                    depth += 1;
                    i += 1;
                }
                '}' => {
                    depth -= 1;
                    i += 1;
                    if depth == 0 {
                        self.push(TokenClass::Interpolation, start, i);
                        self.mode = Mode::Backtick;
                        self.pos = i;
                        self.backtick_body(i, i);
                        return;
                    }
                }
                '\\' => i = (i + 2).min(self.len()),
                _ => i += 1,
            }
        }
        self.push(TokenClass::Interpolation, start, self.len());
        self.mode = Mode::Interpolation { depth };
        self.pos = self.len();
    }
}
