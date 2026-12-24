#![forbid(unsafe_code)]

//! Rhai's character classes and reserved words.

use super::is_bracket;

/// Whether `text` is a Rhai keyword or reserved word.
pub(super) fn is_keyword(text: &str) -> bool {
    matches!(
        text,
        "true"
            | "false"
            | "let"
            | "const"
            | "if"
            | "else"
            | "switch"
            | "do"
            | "while"
            | "until"
            | "loop"
            | "for"
            | "in"
            | "fn"
            | "private"
            | "continue"
            | "break"
            | "return"
            | "throw"
            | "try"
            | "catch"
            | "import"
            | "export"
            | "as"
            | "public"
            | "package"
            | "super"
            | "async"
            | "await"
            | "use"
            | "case"
            | "this"
            | "global"
            | "static"
            | "var"
    )
}

/// Whether `c` may start an identifier.
pub(super) fn is_id_start(c: char) -> bool {
    c == '_' || c.is_alphabetic()
}

/// Whether `c` may continue an identifier.
pub(super) fn is_id_continue(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

/// Whether `c` may appear in a symbolic operator.
pub(super) fn is_symbol(c: char) -> bool {
    matches!(
        c,
        '!' | '$'
            | '%'
            | '&'
            | '*'
            | '+'
            | '-'
            | '.'
            | '/'
            | ':'
            | '<'
            | '='
            | '>'
            | '?'
            | '@'
            | '^'
            | '|'
            | '~'
            | '#'
    )
}

/// Whether `c` is punctuation rather than an operator.
pub(super) fn is_punctuation(c: char) -> bool {
    is_bracket(c) || c == ',' || c == ';'
}

/// The digit predicate for a `0x`/`0o`/`0b` radix prefix, or `None`.
pub(super) fn radix_predicate(prefix: char) -> Option<fn(char) -> bool> {
    match prefix {
        'x' | 'X' => Some(|c: char| c.is_ascii_hexdigit()),
        'o' | 'O' => Some(|c: char| ('0'..='7').contains(&c)),
        'b' | 'B' => Some(|c: char| c == '0' || c == '1'),
        _ => None,
    }
}
