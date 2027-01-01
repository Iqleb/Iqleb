use image::{GenericImageView, Rgba, RgbaImage};
use iqleb_core::{image_frame_thumbnail, image_thumbnail, THUMBNAIL_MAX_SIDE};
use std::path::{Path, PathBuf};

fn animation(directory: &Path, side: u32) -> PathBuf {
    let path = directory.join("anim.gif");
    let mut encoder = image::codecs::gif::GifEncoder::new(std::fs::File::create(&path).unwrap());
    for colour in [[220u8, 30, 30, 255], [30, 220, 30, 255]] {
        let frame = RgbaImage::from_pixel(side, side, Rgba(colour));
        encoder.encode_frame(image::Frame::new(frame)).unwrap();
    }
    path
}

#[test]
fn a_named_frame_of_an_animation_is_the_one_shown() {
    let dir = tempfile::tempdir().unwrap();
    let path = animation(dir.path(), 8);
    let second = image::load_from_memory(&image_frame_thumbnail(&path, 1).unwrap()).unwrap();
    let pixel = second.get_pixel(4, 4);
    assert!(pixel[1] > 200 && pixel[0] < 60, "{pixel:?}");
    assert_eq!(
        image_frame_thumbnail(&path, 0).unwrap(),
        image_thumbnail(&path).unwrap()
    );
}

#[test]
fn a_named_frame_stays_inside_the_size_bound() {
    let dir = tempfile::tempdir().unwrap();
    let path = animation(dir.path(), 700);
    let second = image::load_from_memory(&image_frame_thumbnail(&path, 1).unwrap()).unwrap();
    assert_eq!(
        second.dimensions(),
        (THUMBNAIL_MAX_SIDE, THUMBNAIL_MAX_SIDE)
    );
}

#[test]
fn a_frame_the_file_does_not_hold_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = animation(dir.path(), 8);
    assert!(image_frame_thumbnail(&path, 2).is_err());
    let still = dir.path().join("still.png");
    RgbaImage::from_pixel(4, 4, Rgba([1, 2, 3, 255]))
        .save(&still)
        .unwrap();
    assert!(image_frame_thumbnail(&still, 1).is_err());
}
