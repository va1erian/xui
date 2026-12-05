use super::*;
use crate::backend::headless::{DrawOp, RecordingCanvas};

fn square(side: u32, alpha: u8) -> Image {
    let pixel = [10, 20, 30, alpha];
    Image::from_rgba(side, side, pixel.repeat((side * side) as usize)).expect("image")
}

fn drawn(icon: BitmapIcon, rect: Rect, faded: bool) -> Vec<DrawOp> {
    let mut canvas = RecordingCanvas::new(Rect::new(0, 0, 100, 100), 96);
    draw(&mut canvas, icon, rect, faded);
    canvas.ops
}

#[test]
fn an_empty_handle_draws_nothing_until_filled() {
    let icon = BitmapIcon::empty();
    assert!(!icon.is_ready());
    assert!(drawn(icon, Rect::new(0, 0, 16, 16), false).is_empty());
    let before = bitmap_revision();
    icon.set_images([square(16, 255)]);
    assert!(bitmap_revision() > before, "a fill moves the revision");
    assert!(icon.is_ready());
    assert_eq!(drawn(icon, Rect::new(0, 0, 16, 16), false).len(), 1);
}

#[test]
fn the_nearest_size_is_drawn() {
    let icon = BitmapIcon::from_images([square(16, 255), square(32, 255)]);
    let size_at = |side: i32| match drawn(icon, Rect::new(0, 0, side, side), false).as_slice() {
        [DrawOp::Image(rect, image)] => (rect.width(), image.width()),
        other => panic!("one image expected, got {other:?}"),
    };
    assert_eq!(size_at(16), (16, 16));
    assert_eq!(size_at(32), (32, 32));
    assert_eq!(size_at(24), (24, 32), "the larger picture, scaled down");
    assert_eq!(size_at(64), (64, 32), "the largest when none is big enough");
}

#[test]
fn a_picture_keeps_its_aspect_centred() {
    let wide = Image::from_rgba(32, 16, vec![0xFF; 32 * 16 * 4]).expect("image");
    let icon = BitmapIcon::from_images([wide]);
    match drawn(icon, Rect::new(10, 10, 42, 42), false).as_slice() {
        [DrawOp::Image(rect, _)] => assert_eq!(*rect, Rect::new(10, 18, 42, 34)),
        other => panic!("one image expected, got {other:?}"),
    }
}

#[test]
fn a_faded_picture_has_half_the_alpha() {
    let icon = BitmapIcon::from_images([square(16, 200)]);
    match drawn(icon, Rect::new(0, 0, 16, 16), true).as_slice() {
        [DrawOp::Image(_, image)] => assert_eq!(image.pixel(3, 3), Some([10, 20, 30, 100])),
        other => panic!("one image expected, got {other:?}"),
    }
    match drawn(icon, Rect::new(0, 0, 16, 16), false).as_slice() {
        [DrawOp::Image(_, image)] => assert_eq!(image.pixel(3, 3), Some([10, 20, 30, 200])),
        other => panic!("one image expected, got {other:?}"),
    }
}

#[test]
fn a_released_handle_draws_nothing_and_stays_released() {
    let icon = BitmapIcon::from_images([square(16, 255)]);
    icon.release();
    assert!(drawn(icon, Rect::new(0, 0, 16, 16), false).is_empty());
    icon.set_images([square(16, 255)]);
    assert!(!icon.is_ready());
}

#[test]
fn an_empty_list_clears_the_picture() {
    let icon = BitmapIcon::from_images([square(16, 255)]);
    icon.set_images([]);
    assert!(!icon.is_ready());
}

#[test]
fn handles_fill_from_another_thread() {
    let icon = BitmapIcon::empty();
    std::thread::spawn(move || icon.set_images([square(16, 255)]))
        .join()
        .expect("worker");
    assert!(icon.is_ready());
}
