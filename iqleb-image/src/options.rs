use std::fmt;

use crate::{ImageError, SvgSize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PngPreset {
    #[default]
    Default,
    Fast,
    Best,
}

impl PngPreset {
    pub const ALL: [PngPreset; 3] = [PngPreset::Default, PngPreset::Fast, PngPreset::Best];

    pub const fn as_str(self) -> &'static str {
        match self {
            PngPreset::Default => "default",
            PngPreset::Fast => "fast",
            PngPreset::Best => "best",
        }
    }
}

impl fmt::Display for PngPreset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for PngPreset {
    type Err = ImageError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "default" => Ok(PngPreset::Default),
            "fast" => Ok(PngPreset::Fast),
            "best" => Ok(PngPreset::Best),
            _ => Err(ImageError::InvalidPngPreset {
                given: s.to_string(),
            }),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageOptions {
    quality: u8,
    lossless: bool,
    strip_metadata: bool,
    png_preset: Option<PngPreset>,
    verify: bool,
    max_bytes: Option<u64>,
    svg_size: Option<SvgSize>,
}

pub const MIN_QUALITY: u8 = 1;
pub const MAX_QUALITY: u8 = 100;
pub const DEFAULT_QUALITY: u8 = 90;

impl ImageOptions {
    pub fn new(quality: u8, lossless: bool) -> Result<Self, ImageError> {
        if !(MIN_QUALITY..=MAX_QUALITY).contains(&quality) {
            return Err(ImageError::InvalidQuality { given: quality });
        }
        Ok(ImageOptions {
            quality,
            lossless,
            ..Self::default()
        })
    }

    pub fn max_bytes(&self) -> Option<u64> {
        self.max_bytes
    }

    pub fn with_max_bytes(self, max_bytes: Option<u64>) -> Result<Self, ImageError> {
        if max_bytes == Some(0) {
            return Err(ImageError::InvalidMaxBytes);
        }
        Ok(ImageOptions { max_bytes, ..self })
    }

    pub fn quality(&self) -> u8 {
        self.quality
    }

    pub fn lossless(&self) -> bool {
        self.lossless
    }

    pub fn strip_metadata(&self) -> bool {
        self.strip_metadata
    }

    pub fn png_preset(&self) -> Option<PngPreset> {
        self.png_preset
    }

    pub fn verify(&self) -> bool {
        self.verify
    }

    pub fn svg_size(&self) -> Option<SvgSize> {
        self.svg_size
    }

    pub fn with_quality(self, quality: u8) -> Result<Self, ImageError> {
        Ok(ImageOptions {
            quality: Self::new(quality, self.lossless)?.quality,
            ..self
        })
    }

    pub fn with_lossless(self, lossless: bool) -> Self {
        ImageOptions { lossless, ..self }
    }

    pub fn with_strip_metadata(self, strip_metadata: bool) -> Self {
        ImageOptions {
            strip_metadata,
            ..self
        }
    }

    pub fn with_verify(self, verify: bool) -> Self {
        ImageOptions { verify, ..self }
    }

    pub fn with_svg_size(self, svg_size: Option<SvgSize>) -> Self {
        ImageOptions { svg_size, ..self }
    }

    pub fn with_png_preset(self, png_preset: Option<PngPreset>) -> Self {
        ImageOptions { png_preset, ..self }
    }
}

impl Default for ImageOptions {
    fn default() -> Self {
        ImageOptions {
            quality: DEFAULT_QUALITY,
            lossless: false,
            strip_metadata: false,
            png_preset: None,
            verify: false,
            max_bytes: None,
            svg_size: None,
        }
    }
}
