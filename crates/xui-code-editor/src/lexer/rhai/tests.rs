#![forbid(unsafe_code)]

//! Tests of the Rhai lexer's token classes and carried state.

mod cache;
mod oracle;

use super::*;
use crate::buffer::Buffer;
use crate::lexer::HighlightCache;

/// Lexes a whole string line by line with the raw lexer, returning
/// `(line index, tokens)`.
fn lex_all(text: &str) -> Vec<(usize, Vec<Token>)> {
    let mut state = LexState::default();
    let mut out = Vec::new();
    for (line, text) in text.split('\n').enumerate() {
        let (tokens, next) = lex_line(text, state);
        out.push((line, tokens));
        state = next;
    }
    out
}

/// The class of the tokens on `line` of `text`.
fn class_on(text: &str, line: usize) -> Vec<TokenClass> {
    lex_all(text)
        .into_iter()
        .find(|(index, _)| *index == line)
        .map(|(_, tokens)| tokens.into_iter().map(|token| token.class).collect())
        .unwrap_or_default()
}

/// Lexes a whole string through the [`Highlighter`] trait, line by line.
fn lex_all_via_trait(text: &str) -> Vec<(usize, Vec<Token>, LineState)> {
    let highlighter = RhaiHighlighter;
    let mut state = LineState::default();
    let mut out = Vec::new();
    for (line, text) in text.split('\n').enumerate() {
        let (tokens, next) = highlighter.lex_line(text, &state);
        out.push((line, tokens, next));
        state = next;
    }
    out
}

#[test]
fn keywords_and_identifiers_are_distinguished() {
    let tokens = class_on("let total = value;", 0);
    assert_eq!(tokens[0], TokenClass::Keyword);
    assert_eq!(tokens[1], TokenClass::Identifier);
}

#[test]
fn an_identifier_before_a_paren_is_a_function() {
    let tokens = class_on("fn add(a, b) { add(a, b) }", 0);
    assert_eq!(tokens[0], TokenClass::Keyword, "fn");
    assert_eq!(tokens[1], TokenClass::Function, "add");
    // The last `add` before `(` is a call.
    assert!(
        tokens
            .iter()
            .filter(|c| **c == TokenClass::Function)
            .count()
            >= 2
    );
}

#[test]
fn numbers_cover_radix_and_float_forms() {
    for text in ["42", "0xFF", "0b1010", "0o17", "1_000", "1.5", "1.5e-3"] {
        let (tokens, _) = lex_line(text, LexState::default());
        assert_eq!(tokens.len(), 1, "{text}");
        assert_eq!(tokens[0].class, TokenClass::Number, "{text}");
        assert_eq!(tokens[0].start, 0);
        assert_eq!(tokens[0].end, text.chars().count(), "{text}");
    }
}

#[test]
fn strings_comments_and_operators_are_tokenised() {
    let tokens = class_on(r#"let s = "hi" + 1; /* c */ // d"#, 0);
    assert!(tokens.contains(&TokenClass::String));
    assert!(tokens.contains(&TokenClass::Comment));
    assert!(tokens.contains(&TokenClass::Operator));
    assert!(tokens.contains(&TokenClass::Punctuation));
}

#[test]
fn unexpected_characters_are_tokenised_without_hanging() {
    // A stray backslash and a Unicode mark are neither identifiers nor
    // symbols; the scanner must still consume them.
    let text = "a \\ \u{2026} b";
    let (tokens, state) = lex_line(text, LexState::default());
    assert_eq!(state, LexState::default());
    assert!(tokens.iter().all(|token| token.end > token.start));
    assert_eq!(
        tokens.last().map(|token| token.end),
        Some(text.chars().count())
    );
}

#[test]
fn doc_comments_are_their_own_class() {
    assert_eq!(class_on("/// doc", 0)[0], TokenClass::DocComment);
    assert_eq!(class_on("// normal", 0)[0], TokenClass::Comment);
    assert_eq!(class_on("/** block doc */", 0)[0], TokenClass::DocComment);
    assert_eq!(class_on("/**** not doc */", 0)[0], TokenClass::Comment);
}

#[test]
fn a_block_comment_carries_its_state_across_lines() {
    let (_, state) = lex_line("let x = 1; /* open", LexState::default());
    assert!(matches!(state.mode, Mode::BlockComment { level: 1, .. }));
    let (tokens, state) = lex_line("still a comment", state);
    assert_eq!(tokens[0].class, TokenClass::Comment);
    assert!(matches!(state.mode, Mode::BlockComment { level: 1, .. }));
    let (tokens, state) = lex_line("end */ let y = 2;", state);
    assert_eq!(tokens[0].class, TokenClass::Comment);
    assert_eq!(state, LexState::default());
}

#[test]
fn nested_block_comments_are_counted() {
    let (_, state) = lex_line("/* a /* b */ c", LexState::default());
    assert!(matches!(state.mode, Mode::BlockComment { level: 1, .. }));
    let (_, state) = lex_line("*/ done", state);
    assert_eq!(state, LexState::default());
}

#[test]
fn a_backtick_string_carries_and_interpolates() {
    let (tokens, state) = lex_line("let s = `hello ${name} bye`;", LexState::default());
    let classes: Vec<_> = tokens.iter().map(|t| t.class).collect();
    assert!(classes.contains(&TokenClass::String));
    assert!(classes.contains(&TokenClass::Interpolation));
    assert_eq!(state, LexState::default());
}

#[test]
fn a_multiline_backtick_string_carries_its_state() {
    let (tokens, state) = lex_line("let s = `first", LexState::default());
    assert!(tokens.iter().any(|t| t.class == TokenClass::String));
    assert!(matches!(state.mode, Mode::Backtick));
    let (tokens, state) = lex_line("second`;", state);
    assert_eq!(tokens[0].class, TokenClass::String);
    assert_eq!(state, LexState::default());
}

#[test]
fn a_raw_string_carries_its_state() {
    let (tokens, state) = lex_line("let s = #\"first", LexState::default());
    assert!(tokens.iter().any(|t| t.class == TokenClass::String));
    assert!(matches!(state.mode, Mode::RawString { hashes: 1 }));
    let (tokens, state) = lex_line("second\"#;", state);
    assert_eq!(tokens[0].class, TokenClass::String);
    assert_eq!(state, LexState::default());
}

#[test]
fn hashes_without_a_quote_are_not_a_raw_string() {
    let (tokens, state) = lex_line("a ##", LexState::default());
    assert!(tokens.iter().all(|t| t.class != TokenClass::String));
    assert_eq!(state, LexState::default());
}

#[test]
fn a_double_quoted_string_continues_on_a_trailing_backslash() {
    let (_, state) = lex_line("let s = \"first\\", LexState::default());
    assert!(matches!(state.mode, Mode::DoubleString));
    let (tokens, state) = lex_line("second\";", state);
    assert_eq!(tokens[0].class, TokenClass::String);
    assert_eq!(state, LexState::default());
}

#[test]
fn this_and_other_reserved_words_are_keywords() {
    for word in ["this", "global", "static", "var"] {
        let (tokens, _) = lex_line(word, LexState::default());
        assert_eq!(tokens[0].class, TokenClass::Keyword, "{word}");
    }
}
