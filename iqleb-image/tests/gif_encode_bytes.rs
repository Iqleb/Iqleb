#[path = "support/gif_family.rs"]
#[allow(dead_code)]
mod gif_family;

use gif_family::{fingerprint, Lcg};
use image::{DynamicImage, ImageBuffer};
use iqleb_image::{encode_to_memory, DecodedImage, EncodeFormat, ImageOptions};

fn gif_fingerprint(image: DynamicImage) -> (usize, u64) {
    let bytes = encode_to_memory(
        EncodeFormat::Gif,
        &DecodedImage::from_dynamic(image),
        ImageOptions::default(),
    )
    .unwrap();
    fingerprint(&bytes)
}

fn opaque_rgb() -> DynamicImage {
    let mut lcg = Lcg(1);
    DynamicImage::ImageRgb8(ImageBuffer::from_fn(64, 48, |x, y| {
        let noise = lcg.next() as u8;
        image::Rgb([
            noise ^ (x * 4) as u8,
            noise.wrapping_add((y * 5) as u8),
            (x + y) as u8 ^ (noise >> 3),
        ])
    }))
}

fn rgba_with_few_colours() -> DynamicImage {
    let mut lcg = Lcg(2);
    let palette = [
        [200, 30, 30],
        [30, 200, 30],
        [30, 30, 200],
        [250, 250, 20],
        [10, 10, 10],
        [240, 240, 240],
    ];
    let mut index = 0;
    DynamicImage::ImageRgba8(ImageBuffer::from_fn(64, 48, |_, _| {
        let [r, g, b] = palette[lcg.next() as usize % palette.len()];
        index += 1;
        let alpha = match index % 7 {
            0 => 0,
            3 => 100,
            _ => 255,
        };
        image::Rgba([r, g, b, alpha])
    }))
}

fn rgba_with_many_colours() -> DynamicImage {
    let mut lcg = Lcg(3);
    let mut index = 0;
    DynamicImage::ImageRgba8(ImageBuffer::from_fn(100, 80, |_, _| {
        index += 1;
        let alpha = if index % 9 == 0 { 0 } else { 255 };
        image::Rgba([lcg.next() as u8, lcg.next() as u8, lcg.next() as u8, alpha])
    }))
}

fn rgba_quantised_without_holes() -> DynamicImage {
    let mut lcg = Lcg(6);
    let mut index = 0;
    DynamicImage::ImageRgba8(ImageBuffer::from_fn(100, 80, |_, _| {
        index += 1;
        let alpha = if index % 11 == 0 { 100 } else { 255 };
        image::Rgba([lcg.next() as u8, lcg.next() as u8, lcg.next() as u8, alpha])
    }))
}

fn grey_alpha_with_holes() -> DynamicImage {
    let mut lcg = Lcg(4);
    let mut index = 0;
    DynamicImage::ImageLumaA8(ImageBuffer::from_fn(64, 48, |_, _| {
        index += 1;
        let alpha = if index % 5 == 0 { 0 } else { 255 };
        image::LumaA([lcg.next() as u8, alpha])
    }))
}

fn rgba16_with_holes() -> DynamicImage {
    let mut lcg = Lcg(5);
    let mut index = 0;
    DynamicImage::ImageRgba16(ImageBuffer::from_fn(64, 48, |_, _| {
        index += 1;
        let alpha = if index % 6 == 0 { 0 } else { u16::MAX };
        image::Rgba([
            lcg.next() as u16,
            lcg.next() as u16,
            lcg.next() as u16,
            alpha,
        ])
    }))
}

#[test]
fn gif_bytes_are_pinned_for_palettes_and_for_the_median_cut_quantiser() {
    assert_eq!(gif_fingerprint(opaque_rgb()), (4747, 2134774850310872571));
    assert_eq!(
        gif_fingerprint(rgba_with_few_colours()),
        (1582, 9388710850355076836)
    );
    assert_eq!(
        gif_fingerprint(rgba_with_many_colours()),
        (11067, 2169883805039503453)
    );
    assert_eq!(
        gif_fingerprint(rgba_quantised_without_holes()),
        (11795, 13056924255712949647)
    );
    assert_eq!(
        gif_fingerprint(grey_alpha_with_holes()),
        (4334, 31219269715003412)
    );
    assert_eq!(
        gif_fingerprint(rgba16_with_holes()),
        (4508, 5945103941733452603)
    );
}

fn mostly_black_with_two_near_black_colours() -> DynamicImage {
    DynamicImage::ImageRgb8(ImageBuffer::from_fn(40, 20, |x, _| match x {
        0 => image::Rgb([1, 1, 1]),
        1 => image::Rgb([2, 2, 2]),
        _ => image::Rgb([0, 0, 0]),
    }))
}

fn exactly_256_colours() -> DynamicImage {
    DynamicImage::ImageRgb8(ImageBuffer::from_fn(32, 32, |x, y| {
        let index = (y * 32 + x) as u8;
        image::Rgb([index, index / 2, 255 - index])
    }))
}

fn colours_in_few_buckets() -> DynamicImage {
    DynamicImage::ImageRgb8(ImageBuffer::from_fn(300, 1, |x, _| {
        image::Rgb([100 + (x % 30) as u8, 40 + (x / 30) as u8, 7])
    }))
}

fn two_colours_in_each_of_256_buckets() -> DynamicImage {
    DynamicImage::ImageRgb8(ImageBuffer::from_fn(512, 1, |x, _| {
        let cell = x / 2;
        image::Rgb([(cell % 32 * 8) as u8, (cell / 32 * 8) as u8, (x % 2) as u8])
    }))
}

#[test]
fn gif_bytes_are_pinned_for_palettes_that_fit_and_for_colours_in_few_buckets() {
    assert_eq!(
        gif_fingerprint(mostly_black_with_two_near_black_colours()),
        (96, 12689229048319297779)
    );
    assert_eq!(
        gif_fingerprint(exactly_256_colours()),
        (1523, 12625320170943226334)
    );
    assert_eq!(
        gif_fingerprint(colours_in_few_buckets()),
        (1150, 2164478704086162616)
    );
    assert_eq!(
        gif_fingerprint(two_colours_in_each_of_256_buckets()),
        (1416, 9551620648160007927)
    );
}
