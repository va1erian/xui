#![forbid(unsafe_code)]

//! The drop shadow a popup casts on what it covers.
//!
//! A popup is a node of its window, so no window system shades it. The shadow
//! is drawn outside the node's bounds, inside the overdraw margin every backend
//! allows a painter ([`MARGIN`]); past it the shadow would be cut off with a
//! hard edge, which is what bounds its size.

use crate::backend::{Canvas, GradientStop, LinearGradient, RadialGradient, Rgba};
use crate::geometry::{Point, Rect};
use crate::theme::Theme;

/// How far outside its node a painter may draw, in design units: the backends'
/// overdraw margin.
const MARGIN: i32 = 8;

/// The opacity of the shadow at the popup's edge. A dark surface needs a
/// stronger one to show at all.
const LIGHT_ALPHA: u8 = 0x2E;
const DARK_ALPHA: u8 = 0x80;

/// Draws the shadow of a popup that fills `bounds`, falling slightly downwards.
/// The popup's face is painted over it, so only the part outside shows.
pub(super) fn paint(canvas: &mut dyn Canvas, bounds: Rect, theme: Theme) {
    // Split in whole pixels, so rounding cannot push the sum past the margin.
    let margin = MARGIN * canvas.dpi() as i32 / 96;
    let drop = margin / 4;
    let blur = margin - drop;
    if blur <= 0 || bounds.is_empty() {
        return;
    }
    let alpha = if theme.is_dark {
        DARK_ALPHA
    } else {
        LIGHT_ALPHA
    };
    let stops = stops(theme, alpha);
    let Rect {
        left, right, top, ..
    } = bounds;
    // The top edge of the shadow is under the face; its bottom one is not.
    let (top, bottom) = (top + drop, bounds.bottom + drop);
    let at = |x, y| Point::new(x, y);

    canvas.fill_rect_rgba(
        Rect::new(left, bounds.bottom, right, bottom),
        stops[0].color,
    );
    let sides = [
        (
            Rect::new(left, top - blur, right, top),
            at(left, top),
            at(left, top - blur),
        ),
        (
            Rect::new(left, bottom, right, bottom + blur),
            at(left, bottom),
            at(left, bottom + blur),
        ),
        (
            Rect::new(left - blur, top, left, bottom),
            at(left, top),
            at(left - blur, top),
        ),
        (
            Rect::new(right, top, right + blur, bottom),
            at(right, top),
            at(right + blur, top),
        ),
    ];
    // One gradient moved from side to side, so its stops are allocated once.
    let mut side = LinearGradient::new(at(0, 0), at(0, 0), stops.to_vec());
    for (rect, from, to) in sides {
        (side.start, side.end) = (from, to);
        canvas.fill_rect_linear(rect, &side);
    }
    let corners = [
        (Rect::new(left - blur, top - blur, left, top), left, top),
        (Rect::new(right, top - blur, right + blur, top), right, top),
        (
            Rect::new(left - blur, bottom, left, bottom + blur),
            left,
            bottom,
        ),
        (
            Rect::new(right, bottom, right + blur, bottom + blur),
            right,
            bottom,
        ),
    ];
    let radius = blur as f32;
    let mut corner = RadialGradient::new(at(0, 0), radius, radius, side.stops);
    for (rect, x, y) in corners {
        corner.center = at(x, y);
        canvas.fill_rect_radial(rect, &corner);
    }
}

/// The fall-off from the popup's edge outwards: the square of the distance left
/// to the shadow's end, which looks blurred where a straight ramp shows a band.
fn stops(theme: Theme, alpha: u8) -> [GradientStop; 5] {
    std::array::from_fn(|index| {
        let at = index as f32 / 4.0;
        let left = 1.0 - at;
        let alpha = (f32::from(alpha) * left * left).round() as u8;
        let color = theme.shadow;
        GradientStop::new(at, Rgba::with_alpha(color.r, color.g, color.b, alpha))
    })
}
