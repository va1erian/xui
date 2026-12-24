#![forbid(unsafe_code)]

//! The hand-written, line-incremental Rhai lexer.

mod comments;
mod state;
mod strings;
#[cfg(test)]
mod tests;
mod words;

use super::{Highlighter, LineState, Token, TokenClass, is_bracket};
use state::{LexState, Mode};
use words::{is_id_continue, is_id_start, is_keyword, is_punctuation, is_symbol, radix_predicate};

/// The hand-written Rhai language rules.
///
/// This is the [`Highlighter`] the editor uses when the `rhai-syntax`
/// feature is on. It is a pure value, so it can be copied into every editor.
#[derive(Clone, Copy, Debug, Default)]
pub struct RhaiHighlighter;

impl Highlighter for RhaiHighlighter {
    fn lex_line(&self, line: &str, state: &LineState) -> (Vec<Token>, LineState) {
        let (tokens, end) = lex_line(line, LexState::from_line_state(*state));
        (tokens, end.to_line_state())
    }
}

/// Lexes one line (without its terminator) given the incoming `state`.
///
/// Returns the line's tokens and the state to start the next line with.
fn lex_line(line: &str, state: LexState) -> (Vec<Token>, LexState) {
    let chars: Vec<char> = line.chars().collect();
    let mut lexer = Lexer {
        chars: &chars,
        pos: 0,
        mode: state.mode,
        tokens: Vec::new(),
    };
    lexer.run();
    (lexer.tokens, LexState { mode: lexer.mode })
}

/// The scanner. It walks one line's chars and appends [`Token`]s.
struct Lexer<'a> {
    chars: &'a [char],
    pos: usize,
    mode: Mode,
    tokens: Vec<Token>,
}

impl Lexer<'_> {
    /// The number of chars on the line.
    fn len(&self) -> usize {
        self.chars.len()
    }

    /// The char at `index`, if any.
    fn at(&self, index: usize) -> Option<char> {
        self.chars.get(index).copied()
    }

    /// Pushes a token, dropping empty spans.
    fn push(&mut self, class: TokenClass, start: usize, end: usize) {
        if end > start {
            self.tokens.push(Token { class, start, end });
        }
    }

    /// Runs the scanner: first resume any carried-over mode, then lex code.
    fn run(&mut self) {
        match self.mode.clone() {
            Mode::Code => {}
            Mode::BlockComment { level, doc } => self.block_comment_body(0, 0, level, doc),
            Mode::DoubleString => self.double_string_body(0, 0),
            Mode::Backtick => self.backtick_body(0, 0),
            Mode::RawString { hashes } => self.raw_string_body(0, 0, hashes),
            Mode::Interpolation { depth } => self.interpolation_body(0, depth),
        }
        self.scan_code();
    }

    /// Lexes ordinary code from the current position to the end of the line.
    fn scan_code(&mut self) {
        while self.pos < self.len() {
            let c = self.chars[self.pos];
            if c.is_whitespace() {
                self.pos += 1;
                continue;
            }
            match c {
                '/' if self.at(self.pos + 1) == Some('/') => self.line_comment(),
                '/' if self.at(self.pos + 1) == Some('*') => self.block_comment_start(),
                '"' => self.double_string_body(self.pos, self.pos + 1),
                '`' => self.backtick_body(self.pos, self.pos + 1),
                '#' if self.raw_string_opens() => self.raw_string_start(),
                '\'' => self.char_literal(),
                c if c.is_ascii_digit() => self.number(),
                c if is_id_start(c) => self.identifier(),
                _ => self.symbol(),
            }
        }
    }

    /// Scans a number literal.
    fn number(&mut self) {
        let start = self.pos;
        let mut i = start;
        if self.chars[i] == '0'
            && let Some(prefix) = self.at(i + 1)
            && let Some(valid) = radix_predicate(prefix)
        {
            i += 2;
            while i < self.len() && (self.chars[i] == '_' || valid(self.chars[i])) {
                i += 1;
            }
            self.push(TokenClass::Number, start, i);
            self.pos = i;
            return;
        }
        while i < self.len() && (self.chars[i].is_ascii_digit() || self.chars[i] == '_') {
            i += 1;
        }
        if self.at(i) == Some('.') && self.at(i + 1).is_some_and(|c| c.is_ascii_digit()) {
            i += 1;
            while i < self.len() && (self.chars[i].is_ascii_digit() || self.chars[i] == '_') {
                i += 1;
            }
        }
        if matches!(self.at(i), Some('e' | 'E')) {
            let mut j = i + 1;
            if matches!(self.at(j), Some('+' | '-')) {
                j += 1;
            }
            if self.at(j).is_some_and(|c| c.is_ascii_digit()) {
                i = j;
                while i < self.len() && (self.chars[i].is_ascii_digit() || self.chars[i] == '_') {
                    i += 1;
                }
            }
        }
        self.push(TokenClass::Number, start, i);
        self.pos = i;
    }

    /// Scans an identifier, keyword or function name.
    fn identifier(&mut self) {
        let start = self.pos;
        let mut i = start;
        while i < self.len() && is_id_continue(self.chars[i]) {
            i += 1;
        }
        let text: String = self.chars[start..i].iter().collect();
        let class = if is_keyword(&text) {
            TokenClass::Keyword
        } else if self.next_non_space_is(i, '(') {
            TokenClass::Function
        } else {
            TokenClass::Identifier
        };
        self.push(class, start, i);
        self.pos = i;
    }

    /// Whether the next non-whitespace char from `i` is `wanted`.
    fn next_non_space_is(&self, i: usize, wanted: char) -> bool {
        let mut j = i;
        while j < self.len() && self.chars[j].is_whitespace() {
            j += 1;
        }
        self.at(j) == Some(wanted)
    }

    /// Scans one punctuation char or a run of symbolic operator chars.
    fn symbol(&mut self) {
        let start = self.pos;
        if is_punctuation(self.chars[start]) {
            self.push(TokenClass::Punctuation, start, start + 1);
            self.pos = start + 1;
            return;
        }
        let mut i = start;
        while i < self.len() && is_symbol(self.chars[i]) {
            i += 1;
        }
        // Not every char routed here is symbolic (for example a stray `\` or
        // a Unicode mark). Consume one so the scanner always makes progress.
        if i == start {
            i += 1;
        }
        self.push(TokenClass::Operator, start, i);
        self.pos = i;
    }
}
