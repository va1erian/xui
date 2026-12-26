#![forbid(unsafe_code)]

//! The editor's palette, derived from xui's semantic [`Theme`] tokens.
//!
//! Deriving every colour from the theme means the editor gets light and dark
//! mode for free.

use xui_core::Color;
use xui_core::theme::Theme;

use crate::completion::CompletionKind;
use crate::lexer::TokenClass;

/// The colours the editor paints with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditorTheme {
    /// The text area background.
    pub background: Color,
    /// Body text.
    pub text: Color,
    /// The gutter's background.
    pub gutter_background: Color,
    /// Line numbers and gutter marks.
    pub gutter_text: Color,
    /// The current line's highlight.
    pub current_line: Color,
    /// The selection fill while the editor has focus.
    pub selection: Color,
    /// The selection fill while it does not.
    pub selection_unfocused: Color,
    /// The caret.
    pub caret: Color,
    /// The editor's border.
    pub border: Color,
    /// The border while focused.
    pub border_focused: Color,
    /// Error markers (squiggles and line tints).
    pub error: Color,
    /// Warning markers.
    pub warning: Color,
    /// A breakpoint dot in the gutter.
    pub breakpoint: Color,
    /// The scrollbar thumb.
    pub scrollbar: Color,
    /// The scrollbar track.
    pub scrollbar_track: Color,
    /// Keywords.
    pub keyword: Color,
    /// Identifiers and other plain names.
    pub identifier: Color,
    /// Numeric literals.
    pub number: Color,
    /// String literals.
    pub string: Color,
    /// Interpolated segments inside back-tick strings.
    pub interpolation: Color,
    /// Comments.
    pub comment: Color,
    /// Doc comments.
    pub doc_comment: Color,
    /// Operators.
    pub operator: Color,
    /// Brackets and separators.
    pub punctuation: Color,
    /// Function names.
    pub function: Color,
    /// The fill behind a matched bracket pair.
    pub bracket_match: Color,
    /// The underline of the symbol a Ctrl+click would report.
    pub link: Color,
    /// The completion popup's background.
    pub popup_background: Color,
    /// The completion popup's border.
    pub popup_border: Color,
    /// A candidate's label.
    pub popup_text: Color,
    /// A candidate's dimmer detail note.
    pub popup_detail: Color,
    /// The selected candidate's row fill.
    pub popup_selection: Color,
    /// The selected candidate's label.
    pub popup_selection_text: Color,
}

impl EditorTheme {
    /// Derives the palette from xui's semantic tokens.
    pub fn from_theme(theme: Theme) -> EditorTheme {
        EditorTheme {
            background: theme.input_background,
            text: theme.text,
            gutter_background: theme.surface,
            gutter_text: theme.text_secondary,
            current_line: theme.hover,
            selection: theme.selection,
            selection_unfocused: theme.selection_unfocused,
            caret: theme.text,
            border: theme.input_border,
            border_focused: theme.border_focused,
            error: theme.danger,
            warning: theme.warning,
            breakpoint: theme.danger,
            scrollbar: theme.scrollbar,
            scrollbar_track: theme.scrollbar_track,
            // xui has no syntax-specific tokens, so the classes are derived
            // from its semantic ones. Blending keeps related classes (keyword
            // and function, string and interpolation) visually distinct while
            // still following the theme in both light and dark modes.
            keyword: theme.accent,
            identifier: theme.text,
            number: theme.warning,
            string: theme.danger,
            interpolation: theme.warning.lerp(theme.accent, 0.5),
            comment: theme.text_disabled,
            doc_comment: theme.accent.lerp(theme.text_secondary, 0.4),
            operator: theme.text_secondary,
            punctuation: theme.text,
            function: theme.accent.lerp(theme.background, 0.2),
            bracket_match: theme.selection,
            link: theme.accent,
            // The popup is a transient raised surface, like a menu.
            popup_background: theme.raised,
            popup_border: theme.input_border,
            popup_text: theme.text,
            popup_detail: theme.text_secondary,
            popup_selection: theme.selection,
            popup_selection_text: theme.text,
        }
    }

    /// The colour of the marker letter for a completion candidate of `kind`,
    /// borrowed from the syntax palette so it reads like the same thing in code.
    pub fn kind_color(&self, kind: CompletionKind) -> Color {
        match kind {
            CompletionKind::Keyword => self.keyword,
            CompletionKind::Function | CompletionKind::Method => self.function,
            CompletionKind::Variable => self.identifier,
            CompletionKind::Property => self.number,
            CompletionKind::Module => self.string,
            CompletionKind::Snippet => self.interpolation,
            CompletionKind::Other => self.operator,
        }
    }

    /// The colour for a lexical class.
    pub fn token_color(&self, class: TokenClass) -> Color {
        match class {
            TokenClass::Keyword => self.keyword,
            TokenClass::Identifier => self.identifier,
            TokenClass::Number => self.number,
            TokenClass::String => self.string,
            TokenClass::Interpolation => self.interpolation,
            TokenClass::Comment => self.comment,
            TokenClass::DocComment => self.doc_comment,
            TokenClass::Operator => self.operator,
            TokenClass::Punctuation => self.punctuation,
            TokenClass::Function => self.function,
        }
    }
}

impl Default for EditorTheme {
    fn default() -> EditorTheme {
        EditorTheme::from_theme(Theme::light())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_and_dark_palettes_differ() {
        let light = EditorTheme::from_theme(Theme::light());
        let dark = EditorTheme::from_theme(Theme::dark());
        assert_ne!(light.text, dark.text);
        assert_ne!(light.background, dark.background);
    }

    #[test]
    fn the_selection_uses_the_theme_selection_token() {
        let theme = Theme::light();
        assert_eq!(EditorTheme::from_theme(theme).selection, theme.selection);
    }

    #[test]
    fn every_token_class_has_a_colour() {
        let theme = EditorTheme::default();
        let classes = [
            TokenClass::Keyword,
            TokenClass::Identifier,
            TokenClass::Number,
            TokenClass::String,
            TokenClass::Interpolation,
            TokenClass::Comment,
            TokenClass::DocComment,
            TokenClass::Operator,
            TokenClass::Punctuation,
            TokenClass::Function,
        ];
        for class in classes {
            let _ = theme.token_color(class);
        }
    }

    #[test]
    fn the_syntax_palette_follows_the_light_and_dark_theme() {
        let light = EditorTheme::from_theme(Theme::light());
        let dark = EditorTheme::from_theme(Theme::dark());
        for class in [
            TokenClass::Keyword,
            TokenClass::Identifier,
            TokenClass::Number,
            TokenClass::String,
            TokenClass::Interpolation,
            TokenClass::Comment,
            TokenClass::DocComment,
            TokenClass::Operator,
            TokenClass::Punctuation,
            TokenClass::Function,
        ] {
            assert_ne!(
                light.token_color(class),
                dark.token_color(class),
                "{class:?} should differ between light and dark"
            );
        }
        assert_ne!(light.bracket_match, dark.bracket_match);
    }

    #[test]
    fn the_popup_palette_follows_the_light_and_dark_theme() {
        let light = EditorTheme::from_theme(Theme::light());
        let dark = EditorTheme::from_theme(Theme::dark());
        assert_ne!(light.popup_background, dark.popup_background);
        assert_ne!(light.popup_text, dark.popup_text);
        assert_ne!(light.popup_detail, dark.popup_detail);
        assert_ne!(light.popup_selection, dark.popup_selection);
        for theme in [light, dark] {
            assert_ne!(theme.popup_background, theme.popup_text, "text is legible");
            assert_ne!(theme.popup_text, theme.popup_detail, "detail is dimmer");
        }
    }

    #[test]
    fn every_completion_kind_has_a_colour() {
        let theme = EditorTheme::default();
        for kind in [
            CompletionKind::Keyword,
            CompletionKind::Function,
            CompletionKind::Variable,
            CompletionKind::Property,
            CompletionKind::Method,
            CompletionKind::Module,
            CompletionKind::Snippet,
            CompletionKind::Other,
        ] {
            let _ = theme.kind_color(kind);
        }
    }
}
