#[path = "support/counting_allocator.rs"]
mod counting_allocator;
#[path = "support/zero_png.rs"]
mod zero_png;

use std::sync::Mutex;

use counting_allocator::{peak_above_baseline, Counting};
use image::{ColorType, DynamicImage};
use iqleb_image::{decode_frame, encode_to_memory, DecodedImage, EncodeFormat, ImageOptions};

static SERIAL: Mutex<()> = Mutex::new(());

#[global_allocator]
static ALLOCATOR: Counting = Counting;

const SLACK: usize = 1024 * 1024;

fn encode_peak(image: &DecodedImage) -> (usize, Result<Vec<u8>, iqleb_image::ImageError>) {
    peak_above_baseline(|| encode_to_memory(EncodeFormat::Gif, image, ImageOptions::default()))
}

#[test]
fn a_gif_encode_past_the_ceiling_is_refused_before_the_encoder_allocates() {
    let _serial = SERIAL.lock().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("canvas.png");
    std::fs::write(&path, zero_png::zero_png(8192, 8448, 8, 2)).unwrap();
    let image = decode_frame(&path, 0).unwrap();
    let (peak, result) = encode_peak(&image);
    let refusal = result.unwrap_err().to_string();
    assert!(refusal.contains("needs more memory"), "{refusal}");
    assert!(peak < SLACK, "the refusal allocated {peak} bytes");
}

const SIDE: u32 = 512;

const BIG_SIDE: u32 = 2048;

fn noise(side: u32) -> DynamicImage {
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = move || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 32) as u16
    };
    let mut image = image::ImageBuffer::from_fn(side, side, |_, _| {
        image::Rgba([next(), next(), next(), u16::MAX])
    });
    for pixel in image.pixels_mut().step_by(10) {
        pixel.0[3] = 0;
    }
    DynamicImage::ImageRgba16(image)
}

fn in_every_colour_type() -> Vec<DynamicImage> {
    let source = noise(SIDE);
    vec![
        DynamicImage::ImageLuma8(source.to_luma8()),
        DynamicImage::ImageLumaA8(source.to_luma_alpha8()),
        DynamicImage::ImageRgb8(source.to_rgb8()),
        DynamicImage::ImageRgba8(source.to_rgba8()),
        DynamicImage::ImageLuma16(source.to_luma16()),
        DynamicImage::ImageLumaA16(source.to_luma_alpha16()),
        DynamicImage::ImageRgb16(source.to_rgb16()),
        source.clone(),
        DynamicImage::ImageRgb32F(source.to_rgb32f()),
        DynamicImage::ImageRgba32F(source.to_rgba32f()),
    ]
}

fn charged_bytes_per_pixel(color: ColorType) -> usize {
    match color {
        ColorType::L8 => 6,
        ColorType::La8 | ColorType::L16 => 7,
        ColorType::Rgb8 => 8,
        ColorType::Rgba8 | ColorType::La16 => 9,
        ColorType::Rgb16 => 11,
        ColorType::Rgba16 => 13,
        ColorType::Rgb32F => 17,
        _ => 21,
    }
}

#[test]
fn a_gif_encode_stays_within_its_charge_and_close_to_it() {
    let _serial = SERIAL.lock().unwrap();
    let pixels = (SIDE * SIDE) as usize;
    for source in in_every_colour_type() {
        let color = source.color();
        let held = pixels * usize::from(color.bytes_per_pixel());
        let (peak, result) = encode_peak(&DecodedImage::from_dynamic(source));
        result.unwrap();
        let charged = charged_bytes_per_pixel(color) * pixels;
        assert!(held + peak <= charged + SLACK, "{color:?}");
        assert!(held + peak + pixels >= charged, "{color:?}");
    }
}

fn floating_point_canvas(first_sample: f32) -> DecodedImage {
    let mut samples = vec![0.5f32; 4096 * 4096 * 4];
    samples[0] = first_sample;
    let buffer = image::ImageBuffer::from_raw(4096, 4096, samples).unwrap();
    DecodedImage::from_dynamic(DynamicImage::ImageRgba32F(buffer))
}

#[test]
fn a_floating_point_image_holding_a_nan_is_charged_for_its_zeroed_copy() {
    let _serial = SERIAL.lock().unwrap();
    let (_, result) = encode_peak(&floating_point_canvas(f32::NAN));
    let refusal = result.unwrap_err().to_string();
    assert!(refusal.contains("needs more memory"), "{refusal}");
}

#[test]
fn a_floating_point_image_without_a_nan_is_charged_once() {
    let _serial = SERIAL.lock().unwrap();
    let (_, result) = encode_peak(&floating_point_canvas(0.25));
    result.unwrap();
}

fn incompressible(color: ColorType) -> DecodedImage {
    let source = noise(BIG_SIDE);
    DecodedImage::from_dynamic(match color {
        ColorType::Rgb8 => DynamicImage::ImageRgb8(source.to_rgb8()),
        _ => DynamicImage::ImageRgba8(source.to_rgba8()),
    })
}

fn path_peak_above_baseline(image: &DecodedImage) -> usize {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("out.gif");
    peak_above_baseline(|| {
        iqleb_image::encode_to_path(&path, image, ImageOptions::default()).unwrap()
    })
    .0
}

#[test]
fn the_output_stage_of_an_incompressible_encode_stays_within_the_quantiser_peak() {
    let _serial = SERIAL.lock().unwrap();
    let pixels = (BIG_SIDE * BIG_SIDE) as usize;
    for color in [ColorType::Rgb8, ColorType::Rgba8] {
        let peak = path_peak_above_baseline(&incompressible(color));
        assert!(peak <= 5 * pixels + SLACK, "{color:?} peaked at {peak}");
    }
}
