#![forbid(unsafe_code)]

//! The shared elevation treatment for transient surfaces.
//!
//! Menus, combo popups and tooltips all read as raised above the surface they
//! cover, so they share one painter: a drop shadow, an opaque face and a
//! hairline border. Every popup is a node of its window, so nothing but this
//! painter shades it.
//!
//! [`Unroll`] is the other thing they share: the popup opening and closing.

mod shadow;
mod unroll;

pub(crate) use unroll::Unroll;

use crate::backend::Canvas;
use crate::color::Color;
use crate::geometry::Rect;
use crate::theme::Theme;

/// How much of the text colour is mixed into the border, so a transient
/// surface's edge reads clearly against the surface behind it (the plain card
/// stroke is too faint to outline a floating surface).
const BORDER_MIX: f32 = 0.25;

/// Paints an elevated popup face over the canvas's bounds: a drop shadow around
/// them, the `face` colour and a hairline border more contrasted than a card's.
/// `face` is the surface colour the caller's content is drawn on.
pub(crate) fn paint(canvas: &mut dyn Canvas, theme: Theme, face: Color) {
    let bounds = canvas.bounds();
    shadow::paint(canvas, bounds, theme);
    canvas.clear(face);
    if theme.bevel.a > 0 {
        let top = Rect::new(
            bounds.left + 1,
            bounds.top + 1,
            bounds.right - 1,
            bounds.top + 2,
        );
        canvas.fill_rect_rgba(top, theme.bevel);
    }
    canvas.stroke_rect(bounds, border(theme), 1.0);
}

/// The popup outline colour: the card stroke mixed towards the text colour.
pub(crate) fn border(theme: Theme) -> Color {
    theme.border.lerp(theme.text, BORDER_MIX)
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;
    use crate::backend::headless::{DrawOp, HeadlessBackend};
    use crate::backend::{Backend, NodeKind, NodeSpec, ParentRef, PlatformSpec};

    /// Renders one node whose painter is [`paint`] and returns its draw ops.
    fn ops(theme: Theme) -> Vec<DrawOp> {
        ops_at(96, theme)
    }

    fn ops_at(dpi: u32, theme: Theme) -> Vec<DrawOp> {
        let bounds = Rect::new(10, 10, 110, 60);
        let backend = HeadlessBackend::new();
        let window = backend.open_window(&PlatformSpec::new("test")).unwrap();
        backend.set_window_dpi(window, dpi);
        let node = backend
            .create(
                ParentRef::Window(window),
                &NodeSpec::new(NodeKind::Custom, bounds),
            )
            .unwrap();
        backend.set_painter(
            node,
            Rc::new(move |canvas| paint(canvas, theme, theme.raised)),
        );
        backend.render(node);
        backend.ops(node)
    }

    #[test]
    fn a_popup_casts_a_shadow_then_fills_its_face_and_draws_a_border() {
        let theme = Theme::light();
        let ops = ops(theme);
        let face = Rect::new(10, 10, 110, 60);
        let filled = ops
            .iter()
            .position(|op| matches!(op, DrawOp::Clear(color) if *color == theme.raised))
            .expect("the whole face is filled");
        assert!(filled > 0, "the shadow is drawn under the face: {ops:?}");
        assert!(
            matches!(ops.last(), Some(DrawOp::Stroke(rect, _, _)) if *rect == face),
            "a border closes the surface: {ops:?}"
        );
    }

    /// Backends clip a painter to its bounds and 8 design units around them.
    #[test]
    fn the_shadow_surrounds_the_popup_inside_the_overdraw_margin() {
        for dpi in [96, 120, 144, 168, 192] {
            let margin = 8 * dpi as i32 / 96;
            let ops = ops_at(dpi, Theme::dark());
            let drawn: Vec<Rect> = ops
                .iter()
                .filter_map(|op| match op {
                    DrawOp::FillLinear(rect, _) | DrawOp::FillRadial(rect, _) => Some(*rect),
                    _ => None,
                })
                .collect();
            let left = drawn.iter().map(|r| r.left).min().unwrap();
            let top = drawn.iter().map(|r| r.top).min().unwrap();
            let right = drawn.iter().map(|r| r.right).max().unwrap();
            let bottom = drawn.iter().map(|r| r.bottom).max().unwrap();
            assert!(left < 10 && top < 10 && right > 110 && bottom > 60);
            assert!(left >= 10 - margin && top >= 10 - margin, "{dpi} dpi");
            assert!(right <= 110 + margin && bottom <= 60 + margin, "{dpi} dpi");
        }
    }

    #[test]
    fn the_popup_border_is_more_contrasted_than_a_card_stroke() {
        for theme in [Theme::light(), Theme::dark()] {
            let border = border(theme);
            assert!(
                border.contrast_ratio(theme.raised) > theme.border.contrast_ratio(theme.raised),
                "the popup border must stand out more than the card stroke"
            );
        }
    }
}
