# xui-code-editor

A reusable code-editor widget for [xui](https://github.com/va1erian/xui).

It is one `xui-core` `Custom` node with a painter and an event mapper, built
over pure modules: a `ropey`-backed text buffer with transactional undo, a
monospace-grid view, caret and selection, scrolling with scrollbars,
find/replace (plain or regex), diagnostics markers and incremental syntax
highlighting. It stays pure Rust, so it needs no C++ toolchain, and it copies
and pastes through the backend's portable clipboard.

Highlighting is pluggable. The editor holds a `Highlighter` behind a box, so it
is not generic over the language. `PlainText` is the default and emits no
tokens; the hand-written, line-incremental Rhai lexer ships as `RhaiHighlighter`
behind the `rhai-syntax` feature. Bracket matching works with any highlighter.

## Embedding

```rust,no_run
use xui_core::app::Ui;
use xui_core::geometry::Rect;
use xui_code_editor::Editor;

fn build<M: 'static>(ui: &Ui<M>) -> xui_core::backend::Result<()> {
    let editor = Editor::new(ui, Rect::new(0, 0, 640, 400))?
        .on_change(|text| {
            // Return `Some(message)` to raise an app message, or `None`.
            let _ = text;
            None
        });
    editor.set_text("fn main() {\n}\n");
    editor.goto(1, 0);
    Ok(())
}
```

`Editor::new` gives a plain-text editor. To colour Rhai, enable the feature and
select the highlighter:

```rust,no_run
use xui_core::app::Ui;
use xui_core::geometry::Rect;
use xui_code_editor::{Editor, RhaiHighlighter};

fn build<M: 'static>(ui: &Ui<M>) -> xui_core::backend::Result<Editor<M>> {
    Ok(Editor::new(ui, Rect::new(0, 0, 640, 400))?.with_highlighter(RhaiHighlighter))
}
```

## Gutter clicks

`Editor::on_gutter_click` reports a left press on the line-number gutter as a
zero-based line, the number `Marker::line` counts, so an IDE can toggle a
breakpoint and show it with `set_markers`. Presses below the last line, or in
the strip under the last whole line in view, are not reported.

```rust,ignore
let editor = Editor::new(ui, bounds)?
    .on_gutter_click(|line| Some(Msg::ToggleBreakpoint(line)));

// In `update`, after toggling `line` in the app's own list:
editor.set_markers(
    self.breakpoints
        .iter()
        .map(|&line| Marker::line(line, MarkerKind::Breakpoint))
        .collect(),
);
```

With a mapper set, a gutter press focuses the editor but does not move the
caret, change the selection or start a drag, and both presses of a double click
are reported; the corner under the gutter, beside the horizontal scrollbar,
reports nothing. Without one, a gutter press places the caret.

## Symbol clicks

`Editor::on_symbol_ctrl_click` and `Editor::on_symbol_right_click` report a
click on an identifier, so an IDE can go to its definition or open a context
menu. The `Symbol` holds the identifier's text, its char range (as `select`
takes it) and its zero-based line and column (as `goto` takes them); a right
click also gives the pointer, in device pixels from the editor's top-left
corner.

```rust,ignore
let editor = Editor::new(ui, bounds)?
    .on_symbol_ctrl_click(|symbol| Some(Msg::GoToDefinition(symbol)))
    .on_symbol_right_click(|symbol, at| Some(Msg::SymbolMenu(symbol, at)));

// In `update`, for `Msg::SymbolMenu(symbol, at)`:
let origin = ui.window_bounds(self.editor.id());
self.menu.show_context(origin.left + at.x, origin.top + at.y);
```

A symbol is a run of letters, digits and underscores that does not start with a
digit. The editor does not know the language, so keywords and words in comments
or strings are reported too.

A reported press focuses the editor but leaves the caret and the selection
alone, and both presses of a double click are reported. Elsewhere, or with Shift
or Alt held as well, a Ctrl+click stays an ordinary click, and a right click off
a symbol reports nothing. Without a mapper, nothing changes.

With `on_symbol_ctrl_click` set, the symbol under the pointer is underlined in
`EditorTheme::link` and the pointer becomes a hand while Ctrl is held, so the
user sees what a click would hit. The editor follows the Ctrl key itself only
while it has the focus; otherwise the underline is brought up to date by the
next mouse move. The editor is not told when the whole window loses the focus,
nor, on the canvas backend, when the pointer leaves the window, so the underline
can stay, or appear at the pointer's last position, until the next mouse or key
event corrects it.

## Completion

The popup is language-agnostic: implement `Completer` (or pass a closure) and
hand it to `Editor::with_completer`. It receives the whole text and the caret as
a char offset and returns a `Completion`: where the word being completed starts
and a list of `CompletionItem`s (label, text to insert, optional detail, kind).

```rust,ignore
let editor = Editor::new(ui, bounds)?.with_completer(|text: &str, caret: usize| {
    Some(Completion {
        start: word_start(text, caret),
        items: vec![CompletionItem::new("print", CompletionKind::Function)],
    })
});
```

Ctrl+Space opens the popup; it also opens after a word's second character and
after `.` or `::`, and narrows as you type. Up/Down/PageUp/PageDown move the
selection, Enter or Tab accepts it (one undo step), a click accepts, Escape
closes. `is_completing`, `trigger_completion` and `close_completion` let a host
drive it. It is painted inside the editor, below the caret line (above it when
it does not fit), in the editor theme's popup colours.

## Notepad example

`examples/notepad/` is a small, cross-platform text editor built on the widget:
a menu bar, an editor filling the middle, a find/replace bar and a status bar.
It runs on the portable `xui_canvas::WinitBackend`, so it behaves the same on
Windows, Linux and macOS.

```text
cargo run -p xui-code-editor --example notepad -- path/to/file.txt
```

Features:

* File: New, Open..., Save, Save As..., Quit. Open and Save As use the portable
  `xui_core::FileDialog`, which lists directories and confirms an overwrite; a
  path can also come from the command-line argument. On a backend with a native
  picker the dialog hands off to it, so the app code is unchanged.
* Edit: Undo, Redo, Cut, Copy, Paste, Select All, Find..., Replace...
* Find/replace bar with Next, Previous, Replace, Replace all, a Regex and a
  Match case check box, and a "3 of 17" or error label. Replace all is a single
  undo step.
* Ctrl+click on a word selects its first use in the file; a right click on one
  offers that and Find in a context menu.
* Status bar: `Ln X, Col Y`, selection length, `LF`/`CRLF` and dirty state.
* Unsaved changes are confirmed before New, Open, Quit and the window's close
  button; a failed open or save shows the error and changes nothing. Files are
  written atomically, line endings and a UTF-8 BOM round-trip, and an invalid
  UTF-8 or oversized file is refused.

Shortcuts (the command modifier is Ctrl on Windows/Linux and Cmd on macOS):

| Shortcut | Action |
|---|---|
| Ctrl/Cmd+N | New |
| Ctrl/Cmd+O | Open... |
| Ctrl/Cmd+S | Save |
| Ctrl/Cmd+Shift+S | Save As... |
| Ctrl/Cmd+F | Find... |
| Ctrl/Cmd+H | Replace... |
| F3 / Shift+F3 | Next / previous match |
| Escape | Close the find bar |
| Editor defaults | Ctrl/Cmd+C, X, V, Z, Y, A and navigation |

The pure file and find models live in `document` and `search`, so they are
tested without a window; `scripts/snapshots.*` does not enumerate this crate's
examples, but `tests/notepad_ui.rs` renders the editor and find bar headlessly in
light and dark into `target/snapshots/`.

## Features

* `rhai-syntax`: the `RhaiHighlighter`.

Copy, cut and paste go through the window's portable clipboard
(`Backend::clipboard_text` / `set_clipboard_text`, reached through `Ui`): the
real OS clipboard on the canvas and Direct2D backends, an in-process store on a
backend without one. To use your own clipboard, implement the two-method
`Clipboard` trait (`text`, `set_text`) and pass it to `Editor::with_clipboard`:

```rust,no_run
use xui_code_editor::{Clipboard, Editor};

struct MyOsClipboard;

impl Clipboard for MyOsClipboard {
    fn text(&self) -> Option<String> {
        None // read your OS clipboard here
    }
    fn set_text(&self, _text: &str) {
        // write your OS clipboard here
    }
}

fn install<M: 'static>(editor: Editor<M>) -> Editor<M> {
    editor.with_clipboard(MyOsClipboard)
}
```

## Writing a highlighter

Implement `Highlighter`. It is line-incremental: given the `LineState` carried
from the previous line and the line's text, return this line's `Token`s and the
state to carry on. Pack your state into the opaque `LineState` (a raw `u64`);
the cache compares states to decide when a re-lex has settled into state the
rest of the file already had. Then select it with `Editor::with_highlighter` (or
`Editor::set_highlighter` on a live editor, which re-lexes the whole buffer).

`PlainText` is the whole interface in six lines of logic and a good template.

## Porting checklist

An app that embeds the editor needs to provide:

* An xui backend. `xui-canvas`'s `WinitBackend` on a desktop, or another
  `Backend` implementation on a smaller target.
* One monospace font, through `FontConfig`. The grid measures one advance and
  one line height per font and DPI; a proportional font will not line up.
* Timers for the caret blink. The editor starts its own per-widget timer
  (`Control::set_timer`) and stops it on drop; the host forwards nothing.
* Keyboard events with modifiers. The editor handles `KeyDown` for navigation,
  selection, editing and the usual shortcuts, and needs the backend to report
  Ctrl and Shift.
* A clipboard: the backend's `clipboard_text` / `set_clipboard_text` (the
  default), or your own `Clipboard` implementation passed to
  `Editor::with_clipboard`.

## Limitations

* A monospace grid only; proportional fonts do not line up.
* No word wrap.
* No IME or composition events, so it cannot enter CJK text.
* Columns are char counts, so wide CJK characters and emoji do not line up with
  the grid; use a monospace font with predictable advances.
