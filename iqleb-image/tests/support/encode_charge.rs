use std::io::{Seek, SeekFrom, Write};
use std::sync::atomic::{AtomicU64, Ordering};

use image::{ColorType, DynamicImage};
use iqleb_image::{
    encode, set_address_space_source, set_memory_budget_source, set_total_budget_source,
    DecodedImage, EncodeFormat, ImageError, ImageMemoryDetail, ImageOptions,
};

use super::counting_allocator::peak_above_baseline;

pub const SLACK: usize = 1024 * 1024;

pub const MIB: u64 = 1024 * 1024;

static BUDGET: AtomicU64 = AtomicU64::new(u64::MAX);
static ADDRESS_SPACE: AtomicU64 = AtomicU64::new(0);
pub static SHARE: AtomicU64 = AtomicU64::new(u64::MAX);

struct Discard(u64);

impl Write for Discard {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0 += bytes.len() as u64;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Seek for Discard {
    fn seek(&mut self, _: SeekFrom) -> std::io::Result<u64> {
        Ok(self.0)
    }
}

pub fn follow(budget: u64, address_space: Option<u64>) {
    set_memory_budget_source(|| SHARE.load(Ordering::SeqCst));
    set_total_budget_source(|| BUDGET.load(Ordering::SeqCst));
    set_address_space_source(|| Some(ADDRESS_SPACE.load(Ordering::SeqCst)).filter(|&s| s > 0));
    SHARE.store(budget, Ordering::SeqCst);
    BUDGET.store(budget, Ordering::SeqCst);
    ADDRESS_SPACE.store(address_space.unwrap_or(0), Ordering::SeqCst);
}

pub fn canvas(color: ColorType, width: u32, height: u32) -> DecodedImage {
    DecodedImage::from_dynamic(match color {
        ColorType::L8 => DynamicImage::new_luma8(width, height),
        ColorType::La8 => DynamicImage::new_luma_a8(width, height),
        ColorType::Rgb8 => DynamicImage::new_rgb8(width, height),
        ColorType::Rgba8 => DynamicImage::new_rgba8(width, height),
        ColorType::L16 => DynamicImage::new_luma16(width, height),
        ColorType::La16 => DynamicImage::new_luma_a16(width, height),
        ColorType::Rgb16 => DynamicImage::new_rgb16(width, height),
        ColorType::Rgba16 => DynamicImage::new_rgba16(width, height),
        ColorType::Rgb32F => DynamicImage::new_rgb32f(width, height),
        _ => DynamicImage::new_rgba32f(width, height),
    })
}

pub fn noise(color: ColorType, side: u32, alpha_noise: bool) -> DecodedImage {
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = move || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 32) as u16
    };
    let source = DynamicImage::ImageRgba16(image::ImageBuffer::from_fn(side, side, |_, _| {
        let alpha = if alpha_noise { next() } else { u16::MAX };
        image::Rgba([next(), next(), next(), alpha])
    }));
    DecodedImage::from_dynamic(match color {
        ColorType::L8 => DynamicImage::ImageLuma8(source.to_luma8()),
        ColorType::La8 => DynamicImage::ImageLumaA8(source.to_luma_alpha8()),
        ColorType::Rgb8 => DynamicImage::ImageRgb8(source.to_rgb8()),
        ColorType::Rgba8 => DynamicImage::ImageRgba8(source.to_rgba8()),
        ColorType::L16 => DynamicImage::ImageLuma16(source.to_luma16()),
        ColorType::La16 => DynamicImage::ImageLumaA16(source.to_luma_alpha16()),
        ColorType::Rgb16 => DynamicImage::ImageRgb16(source.to_rgb16()),
        ColorType::Rgba16 => source,
        ColorType::Rgb32F => DynamicImage::ImageRgb32F(source.to_rgb32f()),
        _ => DynamicImage::ImageRgba32F(source.to_rgba32f()),
    })
}

pub fn write_with(
    format: EncodeFormat,
    image: &DecodedImage,
    options: ImageOptions,
) -> (usize, Result<u64, ImageError>) {
    let mut sink = Discard(0);
    peak_above_baseline(|| encode(format, image, options, &mut sink).map(|()| sink.0))
}

pub fn write(format: EncodeFormat, image: &DecodedImage) -> (usize, Result<u64, ImageError>) {
    write_with(format, image, ImageOptions::default())
}

pub fn refusal(error: ImageError) -> (String, String) {
    match error {
        ImageError::EncodeNeedsMemory {
            detail:
                ImageMemoryDetail::DecoderLimits {
                    max_alloc, message, ..
                },
        } => (max_alloc, message),
        other => panic!("not an encode refusal: {other:?}"),
    }
}
