#![forbid(unsafe_code)]

//! [`ComboBox`](super::ComboBox)'s popup geometry, painting and event handling,
//! split from `combobox.rs` so both files stay under the size limit.

use crate::app::Ui;
use crate::backend::{Canvas, Event, TextStyle, WidgetId};
use crate::geometry::{Point, Rect};
use crate::icon::draw_icon;
use crate::message::{Key, MouseButton};
use crate::theme::Theme;
use crate::theme::look;
use crate::widget::popup;

use super::{ARROW, ICON, ICON_GAP, PADDING, ROW, Shared, TEXT_SIZE};

fn pick<T>(cond: bool, yes: T, no: T) -> T {
    if cond { yes } else { no }
}

/// The height of one row of the list.
fn row_height(dpi: u32) -> i32 {
    ROW.to_px(dpi).value().max(1)
}

/// Places the list against the field in the window and returns its rectangle in
/// the field's container, which the popup shares.
fn place<M: 'static>(ui: &Ui<M>, field: WidgetId, s: &Shared<M>) -> Rect {
    let (local, window) = (ui.bounds(field), ui.window_bounds(field));
    let row = row_height(ui.dpi());
    let (count, selected) = (s.items.len(), s.selected.get());
    let rect = s
        .list
        .open(window, ui.popup_area(field), row, count, selected);
    rect.offset(local.left - window.left, local.top - window.top)
}

/// Shows or hides the popup to match `want`, moving it under the field first.
///
/// The open list holds the keyboard focus, as a menu's popup does, so a press
/// anywhere else in the window reaches it as `KillFocus` (see [`dismiss`]).
/// Closing hands the focus back to the field, except after a row press: see
/// [`popup_event`].
pub(super) fn set_open<M: 'static>(
    ui: &Ui<M>,
    (field, popup): (WidgetId, WidgetId),
    s: &Shared<M>,
    want: bool,
) {
    // An empty box has no list to show.
    if want == s.open.get() || (want && s.items.is_empty()) {
        return;
    }
    if want {
        s.open.set(true);
        s.hover.set(None);
        let rect = place(ui, field, s);
        s.unroll.set_upward(s.list.upward());
        s.unroll.open(ui, popup, rect, true);
        // The popup is a sibling created before the widgets below it, so raise
        // it above them or the list draws behind them.
        ui.raise(popup);
        ui.focus(popup);
        ui.invalidate(field);
        ui.invalidate(popup);
    } else {
        hide(ui, (field, popup), s);
        if ui.focus_holder() == Some(popup) {
            ui.focus(field);
        }
    }
}

/// Closes the list and leaves the focus where it is.
fn hide<M: 'static>(ui: &Ui<M>, (field, popup): (WidgetId, WidgetId), s: &Shared<M>) {
    s.open.set(false);
    s.hover.set(None);
    s.unroll.close(ui, popup, || {});
    ui.invalidate(field);
    ui.invalidate(popup);
}

/// Closes the list because it or the field lost the focus, unless the focus
/// only moved between the two: a press on a row or on the field moves it before
/// the press itself arrives. When the list lost the focus to nothing (a press
/// on bare window, the window losing the activation), the field gets it, so
/// the keys carry on in the box. That holds for a list a row press has closed
/// too: it keeps the focus until then.
fn dismiss<M: 'static>(
    ui: &Ui<M>,
    (field, popup): (WidgetId, WidgetId),
    s: &Shared<M>,
    lost: WidgetId,
) {
    let holder = ui.focus_holder();
    if holder == Some(field) || holder == Some(popup) {
        return;
    }
    set_open(ui, (field, popup), s, false);
    if holder.is_none() && lost == popup && ui.is_reachable(field) {
        ui.focus(field);
    }
}

/// Takes the user's choice of `index`: the selection, the field's text and a
/// repaint of both nodes.
fn choose<M: 'static>(
    s: &Shared<M>,
    ui: &Ui<M>,
    (field, popup): (WidgetId, WidgetId),
    index: usize,
) {
    s.selected.set(index);
    if let Some(item) = s.items.get(index) {
        ui.set_text(field, item);
    }
    ui.invalidate(field);
    ui.invalidate(popup);
}

/// The `on_select` message for `index`, if the app maps one.
fn raise_select<M: 'static>(s: &Shared<M>, index: usize) -> Option<M> {
    let mapper = s.on_select.borrow();
    mapper.as_ref().and_then(|mapper| mapper(index))
}

/// The row an event `y` (node-local) on the popup falls on.
fn row_at<M: 'static>(s: &Shared<M>, ui: &Ui<M>, popup: WidgetId, y: i32) -> Option<usize> {
    let height = ui.bounds(popup).height();
    s.list.row_at(y, height, row_height(ui.dpi()))
}

/// Draws item `index`'s icon, if it has one, at the left of `text` and returns
/// `text` moved right past it (unchanged for an item without an icon).
fn lead<M: 'static>(
    s: &Shared<M>,
    canvas: &mut dyn Canvas,
    index: usize,
    text: Rect,
    color: crate::color::Color,
) -> Rect {
    let Some(icon) = s.icons.borrow().get(index).copied().flatten() else {
        return text;
    };
    let dpi = canvas.dpi();
    let side = ICON.to_px(dpi).value();
    let top = text.top + (text.height() - side) / 2;
    let slot = Rect::new(text.left, top, text.left + side, top + side);
    draw_icon(canvas, icon, slot, color, dpi);
    let shift = side + ICON_GAP.to_px(dpi).value();
    Rect::new(
        (text.left + shift).min(text.right),
        text.top,
        text.right,
        text.bottom,
    )
}

/// Paints the field: input background, border, selected text and a chevron.
pub(super) fn paint_field<M: 'static>(
    s: &Shared<M>,
    canvas: &mut dyn Canvas,
    theme: Theme,
    flag: bool,
) {
    let b = canvas.bounds();
    let dpi = canvas.dpi();
    let (pad, arrow) = (PADDING.to_px(dpi).value(), ARROW.to_px(dpi).value());
    look::field(canvas, &theme);
    let color = pick(s.enabled.get(), theme.text, theme.text_disabled);
    let border = pick(s.open.get(), theme.border_focused, theme.input_border);
    look::field_frame(canvas, b, border, &theme);
    let i = b.shrink(pad);
    let text = Rect::new(i.left, i.top, (i.right - arrow).max(i.left), i.bottom);
    if let Some(item) = s.items.get(s.selected.get()) {
        let text = lead(s, canvas, s.selected.get(), text, color);
        canvas.draw_text(item, text, &TextStyle::new(color, TEXT_SIZE).middle());
    }
    let (cx, cy) = (b.right - pad - arrow / 2, b.top + b.height() / 2);
    let half = (arrow / 2).max(2);
    let p1 = Point::new(cx - half, cy - half / 2);
    let p2 = Point::new(cx, cy + half / 2);
    let p3 = Point::new(cx + half, cy - half / 2);
    canvas.draw_line(p1, p2, color, 1.5);
    canvas.draw_line(p2, p3, color, 1.5);
    if flag {
        canvas.stroke_rect(b, theme.accent, 2.0);
    }
}

/// Paints the popup rows in view, highlighting one: the row under the pointer,
/// or the selected row when the pointer is over none.
pub(super) fn paint_popup<M: 'static>(s: &Shared<M>, canvas: &mut dyn Canvas, theme: Theme) {
    let b = canvas.bounds();
    let row = row_height(canvas.dpi());
    let pad = PADDING.to_px(canvas.dpi()).value();
    popup::paint(canvas, theme, theme.surface);
    let current = s.hover.get().unwrap_or(s.selected.get());
    let shown = s.list.shown();
    let first_top = s.list.top(b, row);
    // An unrolling list is shorter than its rows.
    canvas.push_clip(b);
    for (at, index) in shown.enumerate() {
        let Some(item) = s.items.get(index) else {
            break;
        };
        let top = first_top + row * at as i32;
        let rect = Rect::new(b.left, top, b.right, top + row);
        let hot = index == current;
        if hot {
            canvas.fill_rect(rect, theme.accent);
        }
        let hot_color = pick(hot, theme.text_on_accent, theme.text);
        let color = pick(s.enabled.get(), hot_color, theme.text_disabled);
        let style = TextStyle::new(color, TEXT_SIZE).middle();
        let text = lead(s, canvas, index, rect.shrink(pad), color);
        canvas.draw_text(item, text, &style);
    }
    s.list.paint_thumb(canvas, theme, row, s.items.len());
    canvas.pop_clip();
}

/// Handles a key on the field or on the open list: Space/Return toggle, Escape
/// and Tab close, arrows move the selection and raise `on_select`, whether the
/// list is open or not.
fn key<M: 'static>(
    s: &Shared<M>,
    ui: &Ui<M>,
    ids: (WidgetId, WidgetId),
    pressed: Key,
) -> Option<M> {
    match pressed {
        Key::RETURN | Key::SPACE => set_open(ui, ids, s, !s.open.get()),
        Key::ESCAPE | Key::TAB => set_open(ui, ids, s, false),
        Key::UP | Key::DOWN => {
            let cur = s.selected.get();
            let max = s.items.len().saturating_sub(1);
            let next = match pressed {
                Key::DOWN => (cur + 1).min(max),
                _ => cur.saturating_sub(1),
            };
            // The highlight follows the keyboard, away from a resting pointer.
            s.hover.set(None);
            s.list.reveal(next);
            if next != cur {
                choose(s, ui, ids, next);
                return raise_select(s, next);
            }
            ui.invalidate(ids.1);
        }
        _ => {}
    }
    None
}

/// Handles field input: a left press toggles the list, any other press closes
/// it, and keys go to [`key`].
pub(super) fn field_event<M: 'static>(
    s: &Shared<M>,
    ui: &Ui<M>,
    field: WidgetId,
    popup: WidgetId,
    event: &Event,
) -> Option<M> {
    if matches!(event, Event::KillFocus) {
        dismiss(ui, (field, popup), s, field);
        return None;
    }
    if (ui.is_design_mode() && event.is_input()) || !s.enabled.get() {
        return None;
    }
    match event {
        // The second press of a double click arrives as `MouseDoubleClick`.
        Event::MouseDown { button, .. } | Event::MouseDoubleClick { button, .. } => {
            let want = *button == MouseButton::Left && !s.open.get();
            set_open(ui, (field, popup), s, want);
            None
        }
        Event::KeyDown { key: pressed, .. } => key(s, ui, (field, popup), *pressed),
        _ => None,
    }
}

/// Handles popup input: hover highlights, the wheel scrolls, a left click
/// chooses a row, keys do what they do on the field, and losing the focus closes
/// the list.
///
/// A row press leaves the focus on the closed list rather than the field, so an
/// `on_select` handler can tell it from arrowing the closed box, which holds
/// the focus. The next key moves it to the field, and so does losing it to
/// nothing (see [`dismiss`]).
pub(super) fn popup_event<M: 'static>(
    s: &Shared<M>,
    ui: &Ui<M>,
    field: WidgetId,
    popup: WidgetId,
    event: &Event,
) -> Option<M> {
    if matches!(event, Event::KillFocus) {
        dismiss(ui, (field, popup), s, popup);
        return None;
    }
    if (ui.is_design_mode() && event.is_input()) || !s.enabled.get() {
        return None;
    }
    // A list rolling shut is already closed: it takes no presses.
    if !s.open.get() {
        let Event::KeyDown { key: pressed, .. } = event else {
            return None;
        };
        ui.focus(field);
        return key(s, ui, (field, popup), *pressed);
    }
    let hover = match event {
        Event::MouseMove { y, .. } => row_at(s, ui, popup, *y),
        Event::MouseWheel {
            delta,
            horizontal: false,
            y,
            ..
        } => {
            if !s.list.wheel(*delta, s.items.len()) {
                return None;
            }
            ui.invalidate(popup);
            // Another row is under the resting pointer now.
            row_at(s, ui, popup, *y)
        }
        Event::MouseLeave => None,
        Event::KeyDown { key: pressed, .. } => return key(s, ui, (field, popup), *pressed),
        Event::MouseDown {
            y,
            button: MouseButton::Left,
            ..
        }
        | Event::MouseDoubleClick {
            y,
            button: MouseButton::Left,
            ..
        } => {
            let index = row_at(s, ui, popup, *y)?;
            choose(s, ui, (field, popup), index);
            hide(ui, (field, popup), s);
            return raise_select(s, index);
        }
        _ => return None,
    };
    if s.hover.replace(hover) != hover {
        ui.invalidate(popup);
    }
    None
}
