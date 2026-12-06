#![forbid(unsafe_code)]

//! Bitmap icons: full-colour pictures (an icon theme's PNGs) drawn wherever
//! an [`IconRef`](super::IconRef) is taken.
//!
//! An [`IconRef`](super::IconRef) is `Copy`, so a bitmap is not carried in it:
//! a [`BitmapIcon`] is a small handle into a process-wide registry of decoded
//! images. A handle can be made before its pixels exist and filled later from
//! any thread ([`BitmapIcon::set_images`]), so an app decodes on a worker and
//! builds its menus at once; an empty handle draws nothing. Each fill bumps
//! [`bitmap_revision`]. xui's own backends do not watch it: an app that fills
//! a handle after it was first painted invalidates what shows it (a menu
//! popup paints anew whenever it opens), or runs on a backend that compares
//! the revision and repaints (LazyOS's does).
//!
//! A handle lives until [`BitmapIcon::release`]: make one per picture (an
//! icon theme's name, say), not one per repaint.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use crate::backend::Canvas;
use crate::geometry::Rect;
use crate::image::Image;

/// Issues handle identities; never reused, so a released handle draws nothing
/// instead of someone else's picture.
static NEXT: AtomicU64 = AtomicU64::new(1);
/// Bumped whenever a handle's pixels change.
static REVISION: AtomicU64 = AtomicU64::new(0);

/// One handle's pictures: the sizes it was given and, made on first use, the
/// same pictures faded for a disabled entry.
#[derive(Default)]
struct Slot {
    images: Option<Arc<[Image]>>,
    faded: Option<Arc<[Image]>>,
}

fn slots() -> MutexGuard<'static, HashMap<u64, Slot>> {
    static SLOTS: OnceLock<Mutex<HashMap<u64, Slot>>> = OnceLock::new();
    SLOTS
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
}

/// A handle to a registered full-colour icon, drawn in its own colours.
///
/// Give it several sizes of the same picture (16 and 32 pixels, say) and the
/// one nearest the drawn size is used, so a HiDPI window gets the sharp one.
///
/// ```
/// use xui_core::icon::{BitmapIcon, IconRef};
/// use xui_core::image::Image;
///
/// let icon = BitmapIcon::empty(); // draws nothing yet
/// let reference = IconRef::from(icon);
/// // ...later, from a worker thread, once the PNG is decoded:
/// let pixels = Image::from_rgba(16, 16, vec![0xFF; 16 * 16 * 4]).unwrap();
/// icon.set_images([pixels]);
/// assert!(icon.is_ready());
/// # let _ = reference;
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BitmapIcon(u64);

impl BitmapIcon {
    /// An empty handle: it draws nothing until [`BitmapIcon::set_images`].
    pub fn empty() -> BitmapIcon {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        slots().insert(id, Slot::default());
        BitmapIcon(id)
    }

    /// A handle holding `images` from the start.
    pub fn from_images(images: impl IntoIterator<Item = Image>) -> BitmapIcon {
        let icon = BitmapIcon::empty();
        icon.set_images(images);
        icon
    }

    /// Gives the handle its pictures (or replaces them), from any thread. An
    /// empty list leaves it drawing nothing; a released handle stays released.
    pub fn set_images(self, images: impl IntoIterator<Item = Image>) {
        let images: Vec<Image> = images.into_iter().collect();
        if let Some(slot) = slots().get_mut(&self.0) {
            slot.images = (!images.is_empty()).then(|| Arc::from(images));
            slot.faded = None;
        }
        REVISION.fetch_add(1, Ordering::Release);
    }

    /// Whether the handle has a picture to draw.
    pub fn is_ready(self) -> bool {
        slots()
            .get(&self.0)
            .is_some_and(|slot| slot.images.is_some())
    }

    /// Forgets the pictures; the handle (and every copy) then draws nothing.
    pub fn release(self) {
        slots().remove(&self.0);
        REVISION.fetch_add(1, Ordering::Release);
    }

    /// The pictures to draw, faded when `faded`.
    fn images(self, faded: bool) -> Option<Arc<[Image]>> {
        let mut slots = slots();
        let slot = slots.get_mut(&self.0)?;
        let images = slot.images.clone()?;
        if !faded {
            return Some(images);
        }
        let faded = slot
            .faded
            .get_or_insert_with(|| images.iter().map(fade).collect())
            .clone();
        Some(faded)
    }
}

/// Changes whenever a [`BitmapIcon`] gets, changes or loses its pictures.
///
/// A backend may remember the value it last painted with and repaint its
/// windows when it moves, so an icon filled after the first frame shows.
pub fn bitmap_revision() -> u64 {
    REVISION.load(Ordering::Acquire)
}

/// The image best suited to a `side`-pixel square: the smallest at least that
/// large, else the largest.
fn closest(images: &[Image], side: u32) -> Option<&Image> {
    let long = |image: &&Image| image.width().max(image.height());
    images
        .iter()
        .filter(|image| long(image) >= side)
        .min_by_key(long)
        .or_else(|| images.iter().max_by_key(long))
}

/// `image` at half its opacity, for a disabled entry.
fn fade(image: &Image) -> Image {
    let mut pixels = image.pixels().to_vec();
    for alpha in pixels.iter_mut().skip(3).step_by(4) {
        *alpha /= 2;
    }
    Image::from_rgba(image.width(), image.height(), pixels).unwrap_or_else(|_| image.clone())
}

/// Draws `icon` centred in `rect`, as large as fits with its aspect kept.
pub(crate) fn draw(canvas: &mut dyn Canvas, icon: BitmapIcon, rect: Rect, faded: bool) {
    let side = rect.width().min(rect.height());
    if side < 1 {
        return;
    }
    let Some(images) = icon.images(faded) else {
        return;
    };
    let Some(image) = closest(&images, side as u32) else {
        return;
    };
    canvas.draw_image(image, fit(image, rect));
}

/// The largest rectangle with `image`'s aspect centred in `rect`.
fn fit(image: &Image, rect: Rect) -> Rect {
    let (w, h) = (image.width() as i64, image.height() as i64);
    let (rw, rh) = (rect.width() as i64, rect.height() as i64);
    let (width, height) = if w * rh >= h * rw {
        (rw, (h * rw / w).max(1))
    } else {
        ((w * rh / h).max(1), rh)
    };
    let left = rect.left + ((rw - width) / 2) as i32;
    let top = rect.top + ((rh - height) / 2) as i32;
    Rect::new(left, top, left + width as i32, top + height as i32)
}

#[cfg(test)]
#[path = "bitmap_tests.rs"]
mod tests;
