#![forbid(unsafe_code)]

//! The [`Editor`] widget: a single `NodeKind::Custom` xui node with a painter
//! and an event mapper.
//!
//! The widget owns a [`Control`], the shared [`EditorState`] and the app's
//! `on_change`, `on_gutter_click` and symbol click mappers. Everything the app
//! configures goes through this type; the pure buffer, view and edit rules live
//! in their own modules.

use std::cell::RefCell;
use std::rc::Rc;

use xui_core::app::Ui;
use xui_core::backend::{Cursor, NodeKind, NodeSpec, Result, WidgetId};
use xui_core::geometry::Rect;

use crate::events;
use crate::options::Options;
use crate::paint;
use crate::platform;
use crate::state::{EditorState, Effect};
use crate::theme::EditorTheme;

mod commands;
mod content;
mod plugins;
mod searching;
mod symbols;
#[cfg(test)]
mod tests;

use symbols::SymbolMappers;

/// How often the caret blinks, in milliseconds.
const BLINK_MS: u32 = 500;

/// Maps the new text to an optional app message.
type ChangeMapper<M> = Box<dyn Fn(&str) -> Option<M>>;

/// Maps a clicked zero-based line to an optional app message.
type GutterMapper<M> = Box<dyn Fn(usize) -> Option<M>>;

/// The node the editor asks the backend for. It takes Tab itself (to indent
/// and to accept a completion), so a backend that moves focus on Tab must
/// deliver the key to it.
fn node_spec(bounds: Rect) -> NodeSpec {
    NodeSpec::new(NodeKind::Custom, bounds)
        .tab_stop()
        .wants_tab()
}

/// A code editor on a custom xui node.
pub struct Editor<M: 'static> {
    control: xui_core::widget::Control<M>,
    state: Rc<RefCell<EditorState>>,
    on_change: Rc<RefCell<Option<ChangeMapper<M>>>>,
    on_gutter_click: Rc<RefCell<Option<GutterMapper<M>>>>,
    symbols: Rc<SymbolMappers<M>>,
}

impl<M: 'static> Editor<M> {
    /// Creates an editor at `bounds` with the default options.
    pub fn new(ui: &Ui<M>, bounds: Rect) -> Result<Editor<M>> {
        Editor::with_options(ui, bounds, Options::default())
    }

    /// Creates an editor at `bounds` with `options`.
    pub fn with_options(ui: &Ui<M>, bounds: Rect, options: Options) -> Result<Editor<M>> {
        let control = xui_core::widget::Control::new(ui, &node_spec(bounds))?;
        ui.set_cursor(control.id(), Cursor::Text);

        let state = Rc::new(RefCell::new(EditorState::new(
            "",
            options,
            platform::clipboard(ui),
        )));
        let on_change: Rc<RefCell<Option<ChangeMapper<M>>>> = Rc::new(RefCell::new(None));

        let on_gutter_click: Rc<RefCell<Option<GutterMapper<M>>>> = Rc::new(RefCell::new(None));
        let symbols = Rc::new(SymbolMappers::new());

        {
            let state = Rc::clone(&state);
            let theme = ui.theme_handle();
            control.set_painter(Rc::new(move |canvas| {
                let xui_theme = theme.get();
                let editor_theme = EditorTheme::from_theme(xui_theme);
                let state = state.borrow();
                paint::paint(canvas, &state, &editor_theme, &xui_theme);
            }));
        }
        {
            let state = Rc::clone(&state);
            let on_change = Rc::clone(&on_change);
            let on_gutter_click = Rc::clone(&on_gutter_click);
            let symbols = Rc::clone(&symbols);
            let ui = ui.clone();
            let id = control.id();
            control.on_events(move |event| {
                // In design mode the form editor handles input, not the widget.
                if ui.is_design_mode() && event.is_input() {
                    return None;
                }
                let (outcome, effects) = {
                    let mut state = state.borrow_mut();
                    let outcome = events::handle(&mut state, &ui, id, event);
                    (outcome, std::mem::take(&mut state.effects))
                };
                // Outside the borrow: these calls deliver events straight back
                // into this mapper (see `Effect`).
                for effect in effects {
                    match effect {
                        Effect::Focus => ui.focus(id),
                        Effect::Capture => ui.set_capture(id),
                        Effect::ReleaseCapture => ui.release_capture(),
                        Effect::Cursor(cursor) => ui.set_cursor(id, cursor),
                    }
                }
                let outcome = outcome?;
                ui.invalidate(id);
                if let Some(line) = outcome.gutter_line {
                    let mapper = on_gutter_click.borrow();
                    return mapper.as_ref().and_then(|mapper| mapper(line));
                }
                if let Some(press) = outcome.symbol {
                    return symbols.raise(&state, press);
                }
                if outcome.changed {
                    let text = state.borrow().buffer.text();
                    let mapper = on_change.borrow();
                    if let Some(mapper) = mapper.as_ref() {
                        return mapper(&text);
                    }
                }
                None
            });
        }

        // The caret blinks on the control's own timer (xui's per-widget timers),
        // so the host has nothing to forward; the control stops it on drop.
        {
            let state = Rc::clone(&state);
            let ui = ui.clone();
            let id = control.id();
            let _ = control.set_timer(BLINK_MS, move || {
                let mut state = state.borrow_mut();
                if state.focused {
                    state.toggle_blink();
                    drop(state);
                    ui.invalidate(id);
                }
                None
            });
        }

        Ok(Editor {
            control,
            state,
            on_change,
            on_gutter_click,
            symbols,
        })
    }

    /// Maps a text change to the app's message. The closure returns `Some(msg)`
    /// to raise it, or `None` to ignore the change; it receives the new text.
    pub fn on_change(self, mapper: impl Fn(&str) -> Option<M> + 'static) -> Editor<M> {
        *self.on_change.borrow_mut() = Some(Box::new(mapper));
        self
    }

    /// Maps a left press on the line-number gutter to the app's message, for
    /// example to toggle a breakpoint. The closure receives the zero-based
    /// line, as [`Marker::line`](crate::Marker) counts; presses below the last
    /// line, or in the strip under the last whole line in view, are not
    /// reported.
    ///
    /// With a mapper set, a gutter press focuses the editor but leaves the
    /// caret and selection alone, and each press of a double click counts. A
    /// press in the corner under the gutter, beside the horizontal scrollbar,
    /// reports nothing and leaves them alone too.
    /// Without one, a gutter press places the caret.
    ///
    /// The closure may call back into this editor, for instance
    /// [`Editor::set_markers`] to show the breakpoint.
    pub fn on_gutter_click(self, mapper: impl Fn(usize) -> Option<M> + 'static) -> Editor<M> {
        self.state.borrow_mut().gutter_clicks = true;
        *self.on_gutter_click.borrow_mut() = Some(Box::new(mapper));
        self
    }

    /// The widget's node identity.
    pub fn id(&self) -> WidgetId {
        self.control.id()
    }

    /// Gives the editor the keyboard focus.
    pub fn focus(&self) {
        self.control.focus();
    }

    /// Marks the widget selected, so its painter draws a form-editor outline.
    pub fn set_selected(&self, selected: bool) {
        self.state.borrow_mut().selected = selected;
        self.control.set_selected(selected);
    }

    /// Replaces the display options.
    pub fn set_options(&self, options: Options) {
        self.state.borrow_mut().options = options;
        self.control.invalidate();
    }
}
