use std::fmt;
use std::path::Path;

use crate::{unsupported_input, ImageError};

pub const WEBP_MAX_DIMENSION: u32 = 16_383;

pub fn check_target_dimensions(
    format: EncodeFormat,
    width: u32,
    height: u32,
) -> Result<(), ImageError> {
    if let Some(limit) = format.max_dimension() {
        if width > limit || height > limit {
            return Err(ImageError::TargetDimensionsExceeded {
                format: format.label(),
                limit,
                width,
                height,
            });
        }
    }
    crate::icon::check_size(format, width, height)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorType {
    L8,
    La8,
    Rgb8,
    Rgba8,
    L16,
    La16,
    Rgb16,
    Rgba16,
    Rgb32F,
    Rgba32F,
    Other,
}

impl ColorType {
    pub fn pnm_extension(self) -> &'static str {
        match self {
            ColorType::L8 | ColorType::L16 => "pgm",
            ColorType::Rgb8 | ColorType::Rgb16 | ColorType::Rgb32F => "ppm",
            _ => "pam",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ColorType::L8 => "L8",
            ColorType::La8 => "LA8",
            ColorType::Rgb8 => "RGB8",
            ColorType::Rgba8 => "RGBA8",
            ColorType::L16 => "L16",
            ColorType::La16 => "LA16",
            ColorType::Rgb16 => "RGB16",
            ColorType::Rgba16 => "RGBA16",
            ColorType::Rgb32F => "RGB32F",
            ColorType::Rgba32F => "RGBA32F",
            ColorType::Other => "other",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeFormat {
    Png,
    Jpeg,
    Bmp,
    Tiff,
    Webp,
    Gif,
    Tga,
    Pnm,
    Qoi,
    Ico,
    Icns,
}

impl From<EncodeFormat> for DecodeFormat {
    fn from(format: EncodeFormat) -> Self {
        match format {
            EncodeFormat::Png => DecodeFormat::Png,
            EncodeFormat::Jpeg => DecodeFormat::Jpeg,
            EncodeFormat::Bmp => DecodeFormat::Bmp,
            EncodeFormat::Tiff => DecodeFormat::Tiff,
            EncodeFormat::Webp => DecodeFormat::Webp,
            EncodeFormat::Gif => DecodeFormat::Gif,
            EncodeFormat::Tga => DecodeFormat::Tga,
            EncodeFormat::Pnm => DecodeFormat::Pnm,
            EncodeFormat::Qoi => DecodeFormat::Qoi,
            EncodeFormat::Ico => DecodeFormat::Ico,
            EncodeFormat::Icns => DecodeFormat::Icns,
        }
    }
}

impl DecodeFormat {
    pub const ALL: [DecodeFormat; 11] = [
        DecodeFormat::Png,
        DecodeFormat::Jpeg,
        DecodeFormat::Bmp,
        DecodeFormat::Tiff,
        DecodeFormat::Webp,
        DecodeFormat::Gif,
        DecodeFormat::Tga,
        DecodeFormat::Pnm,
        DecodeFormat::Qoi,
        DecodeFormat::Ico,
        DecodeFormat::Icns,
    ];

    pub fn extension(self) -> &'static str {
        match self {
            DecodeFormat::Png => "png",
            DecodeFormat::Jpeg => "jpg",
            DecodeFormat::Bmp => "bmp",
            DecodeFormat::Tiff => "tiff",
            DecodeFormat::Webp => "webp",
            DecodeFormat::Gif => "gif",
            DecodeFormat::Tga => "tga",
            DecodeFormat::Pnm => "pnm",
            DecodeFormat::Qoi => "qoi",
            DecodeFormat::Ico => "ico",
            DecodeFormat::Icns => "icns",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            DecodeFormat::Png => "PNG",
            DecodeFormat::Jpeg => "JPEG",
            DecodeFormat::Bmp => "BMP",
            DecodeFormat::Tiff => "TIFF",
            DecodeFormat::Webp => "WebP",
            DecodeFormat::Gif => "GIF",
            DecodeFormat::Tga => "TGA",
            DecodeFormat::Pnm => "PNM",
            DecodeFormat::Qoi => "QOI",
            DecodeFormat::Ico => "ICO",
            DecodeFormat::Icns => "ICNS",
        }
    }

    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "png" => Some(DecodeFormat::Png),
            "jpg" | "jpeg" | "jfif" => Some(DecodeFormat::Jpeg),
            "bmp" => Some(DecodeFormat::Bmp),
            "tif" | "tiff" => Some(DecodeFormat::Tiff),
            "webp" => Some(DecodeFormat::Webp),
            "gif" => Some(DecodeFormat::Gif),
            "tga" => Some(DecodeFormat::Tga),
            "pbm" | "pgm" | "ppm" | "pnm" | "pam" => Some(DecodeFormat::Pnm),
            "qoi" => Some(DecodeFormat::Qoi),
            "ico" => Some(DecodeFormat::Ico),
            "icns" => Some(DecodeFormat::Icns),
            _ => None,
        }
    }

    pub fn from_signature(head: &[u8]) -> Option<Self> {
        match head {
            [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n', ..] => Some(DecodeFormat::Png),
            [0xff, 0xd8, 0xff, ..] => Some(DecodeFormat::Jpeg),
            [b'G', b'I', b'F', b'8', b'7' | b'9', b'a', ..] => Some(DecodeFormat::Gif),
            [b'I', b'I', b'*' | b'+', 0, ..] | [b'M', b'M', 0, b'*' | b'+', ..] => {
                Some(DecodeFormat::Tiff)
            }
            [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => {
                Some(DecodeFormat::Webp)
            }
            [b'q', b'o', b'i', b'f', ..] => Some(DecodeFormat::Qoi),
            [b'i', b'c', b'n', b's', ..] => Some(DecodeFormat::Icns),
            [0, 0, 1, 0, count_low, count_high, ..] if (*count_low, *count_high) != (0, 0) => {
                Some(DecodeFormat::Ico)
            }
            [b'P', b'1'..=b'7', b' ' | b'\t' | b'\n' | b'\r', ..] => Some(DecodeFormat::Pnm),
            [b'B', b'M', _, _, _, _, 0, 0, 0, 0, o0, o1, o2, o3, ..]
                if u32::from_le_bytes([*o0, *o1, *o2, *o3]) >= 26 =>
            {
                Some(DecodeFormat::Bmp)
            }
            _ => None,
        }
    }

    pub fn from_path(path: &Path) -> Result<Self, ImageError> {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .ok_or_else(|| unsupported_input(path))?;
        Self::from_extension(ext).ok_or_else(|| unsupported_input(path))
    }

    pub fn image_format(self) -> Option<image::ImageFormat> {
        match self {
            DecodeFormat::Png => Some(image::ImageFormat::Png),
            DecodeFormat::Jpeg => Some(image::ImageFormat::Jpeg),
            DecodeFormat::Bmp => Some(image::ImageFormat::Bmp),
            DecodeFormat::Tiff => Some(image::ImageFormat::Tiff),
            DecodeFormat::Webp => Some(image::ImageFormat::WebP),
            DecodeFormat::Gif => Some(image::ImageFormat::Gif),
            DecodeFormat::Tga => Some(image::ImageFormat::Tga),
            DecodeFormat::Pnm => Some(image::ImageFormat::Pnm),
            DecodeFormat::Qoi => Some(image::ImageFormat::Qoi),
            DecodeFormat::Ico => Some(image::ImageFormat::Ico),
            DecodeFormat::Icns => None,
        }
    }

    pub(crate) fn hint(self) -> image::error::ImageFormatHint {
        self.image_format().map_or_else(
            || image::error::ImageFormatHint::Name(self.label().to_string()),
            Into::into,
        )
    }

    pub(crate) fn is_icon(self) -> bool {
        matches!(self, DecodeFormat::Ico | DecodeFormat::Icns)
    }
}

const TGA_FOOTER: &[u8; 18] = b"TRUEVISION-XFILE.\0";

pub(crate) fn has_tga_footer(bytes: &[u8]) -> bool {
    bytes.ends_with(TGA_FOOTER)
}

impl fmt::Display for DecodeFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncodeFormat {
    Png,
    Jpeg,
    Bmp,
    Tiff,
    Webp,
    Gif,
    Tga,
    Pnm,
    Qoi,
    Ico,
    Icns,
}

impl EncodeFormat {
    pub const ALL: [EncodeFormat; 11] = [
        EncodeFormat::Png,
        EncodeFormat::Jpeg,
        EncodeFormat::Bmp,
        EncodeFormat::Tiff,
        EncodeFormat::Webp,
        EncodeFormat::Gif,
        EncodeFormat::Tga,
        EncodeFormat::Pnm,
        EncodeFormat::Qoi,
        EncodeFormat::Ico,
        EncodeFormat::Icns,
    ];

    pub fn extension(self) -> &'static str {
        DecodeFormat::from(self).extension()
    }

    pub fn max_dimension(self) -> Option<u32> {
        matches!(self, EncodeFormat::Webp).then_some(WEBP_MAX_DIMENSION)
    }

    pub fn label(self) -> &'static str {
        DecodeFormat::from(self).label()
    }

    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "png" => Some(EncodeFormat::Png),
            "jpg" | "jpeg" => Some(EncodeFormat::Jpeg),
            "bmp" => Some(EncodeFormat::Bmp),
            "tif" | "tiff" => Some(EncodeFormat::Tiff),
            "webp" => Some(EncodeFormat::Webp),
            "gif" => Some(EncodeFormat::Gif),
            "tga" => Some(EncodeFormat::Tga),
            "pgm" | "ppm" | "pnm" | "pam" => Some(EncodeFormat::Pnm),
            "qoi" => Some(EncodeFormat::Qoi),
            "ico" => Some(EncodeFormat::Ico),
            "icns" => Some(EncodeFormat::Icns),
            _ => None,
        }
    }

    pub const fn supports_lossless(self) -> bool {
        !matches!(self, EncodeFormat::Jpeg | EncodeFormat::Gif)
    }

    pub fn image_format(self) -> Option<image::ImageFormat> {
        DecodeFormat::from(self).image_format()
    }

    pub const fn restricts_size(self) -> bool {
        matches!(
            self,
            EncodeFormat::Webp | EncodeFormat::Ico | EncodeFormat::Icns
        )
    }
}

impl fmt::Display for EncodeFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}
