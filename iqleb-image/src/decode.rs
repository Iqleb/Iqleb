use image::GenericImageView;

use crate::resolution::Resolution;
use crate::svg::SvgIgnored;
use crate::{ColorType, ImageError};

#[cfg(test)]
use crate::guard;

const SRGB_PROFILE: &[u8] = include_bytes!("srgb.icc");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawPreview {
    untagged_colour: bool,
}

impl RawPreview {
    pub(crate) fn new(untagged_colour: bool) -> Self {
        RawPreview { untagged_colour }
    }

    pub fn untagged_colour(self) -> bool {
        self.untagged_colour
    }
}

#[derive(Debug, Clone)]
pub struct DecodedImage {
    inner: image::DynamicImage,
    icc: Option<Vec<u8>>,
    reduced_from: Option<image::ColorType>,
    resolution: Option<Resolution>,
    svg_ignored: Vec<SvgIgnored>,
    converted_from: Option<&'static str>,
    raw_preview: Option<RawPreview>,
    skipped_gif_bytes: u64,
    camera_data: bool,
}

impl DecodedImage {
    pub fn from_rgba8(width: u32, height: u32, pixels: Vec<u8>) -> Result<Self, ImageError> {
        let expected = width as usize * height as usize * 4;
        if pixels.len() != expected {
            return Err(ImageError::InvalidPixels {
                width,
                height,
                color: ColorType::Rgba8.label(),
                got: pixels.len(),
                expected,
            });
        }
        let image = image::RgbaImage::from_raw(width, height, pixels)
            .expect("length checked against width * height * 4 above");
        Ok(DecodedImage::from_dynamic(image::DynamicImage::ImageRgba8(
            image,
        )))
    }

    pub fn from_srgb_rgb8(width: u32, height: u32, pixels: Vec<u8>) -> Result<Self, ImageError> {
        let expected = width as usize * height as usize * 3;
        if pixels.len() != expected {
            return Err(ImageError::InvalidPixels {
                width,
                height,
                color: ColorType::Rgb8.label(),
                got: pixels.len(),
                expected,
            });
        }
        let image = image::RgbImage::from_raw(width, height, pixels)
            .expect("length checked against width * height * 3 above");
        Ok(DecodedImage {
            icc: Some(SRGB_PROFILE.to_vec()),
            ..DecodedImage::from_dynamic(image::DynamicImage::ImageRgb8(image))
        })
    }

    pub fn width(&self) -> u32 {
        self.inner.width()
    }

    pub fn height(&self) -> u32 {
        self.inner.height()
    }

    pub fn color_type(&self) -> ColorType {
        color_type_from(self.inner.color())
    }

    pub fn to_rgba8(&self) -> (u32, u32, Vec<u8>) {
        let rgba = self.inner.to_rgba8();
        (rgba.width(), rgba.height(), rgba.into_raw())
    }

    pub fn thumbnail(&self, max_side: u32) -> DecodedImage {
        if self.width() <= max_side && self.height() <= max_side {
            return self.clone();
        }
        DecodedImage {
            inner: self.inner.thumbnail(max_side, max_side),
            icc: self.icc.clone(),
            reduced_from: self.reduced_from,
            resolution: self.resolution,
            svg_ignored: self.svg_ignored.clone(),
            converted_from: self.converted_from,
            raw_preview: self.raw_preview,
            skipped_gif_bytes: self.skipped_gif_bytes,
            camera_data: self.camera_data,
        }
    }

    pub fn has_transparency(&self) -> bool {
        if let Some(pixels) = self.inner.as_rgba8() {
            return pixels.pixels().any(|pixel| pixel[3] < u8::MAX);
        }
        self.inner.color().has_alpha()
            && self.inner.pixels().any(|(_, _, pixel)| pixel[3] < u8::MAX)
    }

    pub fn has_partial_transparency(&self) -> bool {
        self.inner.color().has_alpha()
            && self
                .inner
                .pixels()
                .any(|(_, _, pixel)| (1..u8::MAX).contains(&pixel[3]))
    }

    pub(crate) fn inner(&self) -> &image::DynamicImage {
        &self.inner
    }

    pub(crate) fn without_nan(&self) -> Option<DecodedImage> {
        let samples = match &self.inner {
            image::DynamicImage::ImageRgb32F(p) => p.as_raw(),
            image::DynamicImage::ImageRgba32F(p) => p.as_raw(),
            _ => return None,
        };
        if !samples.iter().any(|s| s.is_nan()) {
            return None;
        }
        let mut copy = self.clone();
        let samples: &mut [f32] = match &mut copy.inner {
            image::DynamicImage::ImageRgb32F(p) => p,
            image::DynamicImage::ImageRgba32F(p) => p,
            _ => unreachable!(),
        };
        samples
            .iter_mut()
            .filter(|s| s.is_nan())
            .for_each(|s| *s = 0.0);
        Some(copy)
    }

    pub fn from_dynamic(inner: image::DynamicImage) -> Self {
        DecodedImage {
            inner,
            icc: None,
            reduced_from: None,
            resolution: None,
            svg_ignored: Vec::new(),
            converted_from: None,
            raw_preview: None,
            skipped_gif_bytes: 0,
            camera_data: false,
        }
    }

    pub fn icc_profile(&self) -> Option<&[u8]> {
        self.icc.as_deref()
    }

    pub fn reduced_from(&self) -> Option<image::ColorType> {
        self.reduced_from
    }

    pub(crate) fn with_reduced_from(self, reduced_from: Option<image::ColorType>) -> Self {
        DecodedImage {
            reduced_from,
            ..self
        }
    }

    pub fn resolution(&self) -> Option<Resolution> {
        self.resolution
    }

    pub(crate) fn with_resolution(self, resolution: Option<Resolution>) -> Self {
        DecodedImage {
            resolution: resolution.and_then(Resolution::storable),
            ..self
        }
    }

    pub fn svg_ignored(&self) -> &[SvgIgnored] {
        &self.svg_ignored
    }

    pub(crate) fn with_svg_ignored(self, svg_ignored: Vec<SvgIgnored>) -> Self {
        DecodedImage {
            svg_ignored,
            ..self
        }
    }

    pub fn converted_from(&self) -> Option<&'static str> {
        self.converted_from
    }

    pub(crate) fn with_converted_from(self, converted_from: Option<&'static str>) -> Self {
        DecodedImage {
            converted_from,
            ..self
        }
    }

    pub fn skipped_gif_bytes(&self) -> u64 {
        self.skipped_gif_bytes
    }

    pub(crate) fn with_skipped_gif_bytes(self, skipped_gif_bytes: u64) -> Self {
        DecodedImage {
            skipped_gif_bytes,
            ..self
        }
    }

    pub fn holds_camera_data(&self) -> bool {
        self.camera_data
    }

    pub(crate) fn with_camera_data(self, camera_data: bool) -> Self {
        DecodedImage {
            camera_data,
            ..self
        }
    }

    pub fn raw_preview(&self) -> Option<RawPreview> {
        self.raw_preview
    }

    pub(crate) fn with_raw_preview(self, raw_preview: Option<RawPreview>) -> Self {
        DecodedImage {
            raw_preview,
            ..self
        }
    }

    pub(crate) fn with_icc_profile(self, icc: Option<Vec<u8>>) -> Self {
        DecodedImage { icc, ..self }
    }
}

pub(crate) fn color_type_from(color: image::ColorType) -> ColorType {
    match color {
        image::ColorType::L8 => ColorType::L8,
        image::ColorType::La8 => ColorType::La8,
        image::ColorType::Rgb8 => ColorType::Rgb8,
        image::ColorType::Rgba8 => ColorType::Rgba8,
        image::ColorType::L16 => ColorType::L16,
        image::ColorType::La16 => ColorType::La16,
        image::ColorType::Rgb16 => ColorType::Rgb16,
        image::ColorType::Rgba16 => ColorType::Rgba16,
        image::ColorType::Rgb32F => ColorType::Rgb32F,
        image::ColorType::Rgba32F => ColorType::Rgba32F,
        _ => ColorType::Other,
    }
}

pub(crate) use header::read_header_path_as;
pub use header::{read_header_from_memory, read_header_from_path};
pub use inspect::{
    inspect_summary, pnm_output_extension, read_summary_from_path, HeaderSummary, InspectSummary,
};
pub use memory::decode_from_memory;
pub use page_frame::{page_frame, PageFrame};
pub(crate) use path::decode_path_as;
pub use path::{decode_for_inspection, decode_from_path};

mod header;
mod inspect;
mod memory;
mod open;
mod page_frame;
mod path;

#[cfg(test)]
mod tests;
