#[path = "support/counting_allocator.rs"]
mod counting_allocator;

use std::sync::Mutex;

use counting_allocator::{peak_above_baseline, Counting};
use image::codecs::webp::WebPEncoder;
use image::{DynamicImage, ExtendedColorType, GrayImage};
use iqleb_image::{encode_to_memory, DecodedImage, EncodeFormat, ImageOptions};

static SERIAL: Mutex<()> = Mutex::new(());

#[global_allocator]
static ALLOCATOR: Counting = Counting;

const SIDE: u32 = 2048;
const SLACK: usize = 1024 * 1024;

fn striped(side: u32) -> GrayImage {
    GrayImage::from_fn(side, side, |_, y| {
        image::Luma([if y % 64 == 0 { 255 } else { 0 }])
    })
}

fn encode_peak_above_decoded(image: &DecodedImage) -> usize {
    peak_above_baseline(|| {
        encode_to_memory(EncodeFormat::Webp, image, ImageOptions::default()).unwrap()
    })
    .0
}

fn previous_encoding(image: &DynamicImage) -> Vec<u8> {
    let rgba = image.to_rgba8();
    let mut out = Vec::new();
    WebPEncoder::new_lossless(&mut out)
        .encode(
            rgba.as_raw(),
            rgba.width(),
            rgba.height(),
            ExtendedColorType::Rgba8,
        )
        .unwrap();
    out
}

#[test]
fn webp_encode_allocates_one_rgba_copy_beyond_the_rgba_input_and_two_beyond_l8() {
    let _serial = SERIAL.lock().unwrap();
    let pixels = SIDE as usize * SIDE as usize;
    let gray = DynamicImage::ImageLuma8(striped(SIDE));
    let rgba = DynamicImage::ImageRgba8(gray.to_rgba8());
    for (image, bytes_per_pixel) in [(gray, 8), (rgba, 4)] {
        let color = image.color();
        let peak = encode_peak_above_decoded(&DecodedImage::from_dynamic(image));
        assert!(
            peak <= bytes_per_pixel * pixels + SLACK,
            "{color:?}: encode peaked {peak} bytes above the decoded image, over {bytes_per_pixel} B/px"
        );
    }
}

#[test]
fn webp_bitstream_is_unchanged_for_8_bit_inputs() {
    let _serial = SERIAL.lock().unwrap();
    let gray = DynamicImage::ImageLuma8(striped(64));
    let mut rgba = gray.to_rgba8();
    for (i, pixel) in rgba.pixels_mut().enumerate() {
        pixel.0 = [i as u8, (i / 7) as u8, (i / 13) as u8, (i / 3) as u8];
    }
    let rgba = DynamicImage::ImageRgba8(rgba);
    for image in [
        gray,
        DynamicImage::ImageLumaA8(rgba.to_luma_alpha8()),
        DynamicImage::ImageRgb8(rgba.to_rgb8()),
        rgba,
    ] {
        let expected = previous_encoding(&image);
        let color = image.color();
        let actual = encode_to_memory(
            EncodeFormat::Webp,
            &DecodedImage::from_dynamic(image),
            ImageOptions::default(),
        )
        .unwrap();
        assert!(actual == expected, "{color:?} WebP bitstream changed");
    }
}
