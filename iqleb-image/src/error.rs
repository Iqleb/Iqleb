use std::fmt;

use thiserror::Error;

use crate::{counted, empty_axis_text, grouped, MAX_IMAGE_DIMENSION, MIN_QUALITY};

#[derive(Debug, Error)]
pub enum ImageError {
    #[error("'{path}' isn't an image Iqleb reads — expected {supported}.")]
    UnsupportedInput { path: String, supported: String },

    #[error("'{path}' isn't a valid {format} image: {source}")]
    InvalidImage {
        path: String,
        format: &'static str,
        #[source]
        source: image::ImageError,
    },

    #[error("'{path}' has the extension of {expected} but holds {actual} data; rename it to .{extension}.")]
    WrongExtension {
        path: String,
        expected: &'static str,
        actual: &'static str,
        extension: &'static str,
    },

    #[error("The input isn't a valid {format} image: {source}")]
    InvalidImageData {
        format: &'static str,
        #[source]
        source: image::ImageError,
    },

    #[error("'{path}' is a JPEG variant Iqleb can't read ({variant}); re-save it as a baseline or progressive Huffman JPEG.")]
    UnsupportedJpegVariant { path: String, variant: String },

    #[error("'{path}' is a BMP variant Iqleb can't read ({variant}).")]
    UnsupportedBmpVariant { path: String, variant: String },

    #[error("'{path}' page {page} uses a TIFF variant Iqleb can't read ({variant}).")]
    UnsupportedTiffPage {
        path: String,
        page: usize,
        variant: String,
    },

    #[error("'{path}' isn't a valid SVG image: {reason}")]
    InvalidSvg { path: String, reason: String },

    #[error("'{path}' isn't a valid SVG image: {reason}")]
    InvalidSvgParse { path: String, reason: String },

    #[error("'{path}' can't be rendered as an SVG: {reason}.")]
    UnsupportedSvg { path: String, reason: String },

    #[error("'{path}' isn't a valid Photoshop image: {reason}.")]
    InvalidPsd { path: String, reason: String },

    #[error("'{path}' isn't a valid Photoshop image: {reason}.")]
    InvalidPsdRead { path: String, reason: String },

    #[error("'{path}' can't be read as a Photoshop image: {reason}.")]
    UnsupportedPsd { path: String, reason: String },

    #[error("'{path}' isn't a valid camera RAW file: {reason}.")]
    InvalidRaw { path: String, reason: String },

    #[error("'{path}' can't be read as a camera RAW picture: {reason}.")]
    UnsupportedRaw { path: String, reason: String },

    #[error("Reading was cancelled.")]
    DecodeCancelled,

    #[error("Could not read '{path}': {source}")]
    Read {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error("Could not write '{path}': {source}")]
    Write {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error("Failed to encode {format}: {source}")]
    EncodeFailed {
        format: &'static str,
        #[source]
        source: image::ImageError,
    },

    #[error(
        "{format} output is limited to {} px per side — the image is {width}×{height} px.",
        grouped(*limit)
    )]
    TargetDimensionsExceeded {
        format: &'static str,
        limit: u32,
        width: u32,
        height: u32,
    },

    #[error(
        "{format} files hold only {allowed}; the image is {width}×{height} px. Iqleb doesn't resize, so use an image that already has one of those sizes."
    )]
    IconSizeNotAllowed {
        format: &'static str,
        width: u32,
        height: u32,
        allowed: String,
    },

    #[error(
        "Two images are both {width}×{height} px; an {format} file holds one image of each size."
    )]
    IconSizeRepeated {
        format: &'static str,
        width: u32,
        height: u32,
    },

    #[error("An {format} file holds at most {limit} images; {count} were given.")]
    IconTooManyImages {
        format: &'static str,
        count: usize,
        limit: usize,
    },

    #[error("Image quality must be between 1 and 100 (got {given}).")]
    InvalidQuality { given: u8 },

    #[error("The maximum output size must be at least 1 byte.")]
    InvalidMaxBytes,

    #[error("A maximum output size applies only to JPEG output, not {format}.")]
    MaxBytesNotJpeg { format: &'static str },

    #[error(
        "Can't fit {width}×{height} px within {}: even quality {MIN_QUALITY} gives a larger JPEG. Iqleb doesn't resize or crop to meet a size, so raise the limit.",
        counted(*limit, "byte")
    )]
    MaxBytesUnattainable { limit: u64, width: u32, height: u32 },

    #[error("Encoding was cancelled.")]
    EncodeCancelled,

    #[error("PNG preset must be one of: default, fast, best (got '{given}').")]
    InvalidPngPreset { given: String },

    #[error("{width}x{height} {color} image needs {expected} pixel bytes, but {got} were given.")]
    InvalidPixels {
        width: u32,
        height: u32,
        color: &'static str,
        got: usize,
        expected: usize,
    },

    #[error("'{format}' has no lossless encoder — {reason}")]
    NoLosslessMode {
        format: &'static str,
        reason: &'static str,
    },

    #[error("Lossless output (--lossless on the command line) isn't available for {format}: its encoder cannot preserve {color:?} sample depth and channels.")]
    LosslessColorUnsupported {
        format: &'static str,
        color: image::ColorType,
    },

    #[error("Lossless output (--lossless on the command line) isn't available for {format}: Iqleb reads a 16-bit animated PNG ({color:?}) at 8 bits, so exact sample preservation can't be kept for any target.")]
    LosslessReducedOnRead {
        format: &'static str,
        color: image::ColorType,
    },

    #[error(
        "'{path}' is {} px {axis}; Iqleb reads images at most {} px wide and tall",
        grouped(*size),
        grouped(MAX_IMAGE_DIMENSION)
    )]
    AxisTooLarge {
        path: String,
        axis: ImageAxis,
        size: u32,
    },

    #[error("'{path}' isn't a valid {format} image: {}", empty_axis_text(*width, *height))]
    EmptyAxis {
        path: String,
        format: &'static str,
        width: u32,
        height: u32,
    },

    #[error("'{path}' needs more memory to decode than is safe to use — {detail}")]
    NeedsMemory {
        path: String,
        detail: ImageMemoryDetail,
    },

    #[error("writing this image needs more memory than is safe to use — {detail}")]
    EncodeNeedsMemory { detail: ImageMemoryDetail },

    #[error("{detail}")]
    VerificationMismatch { level: &'static str, detail: String },

    #[error("Verification was cancelled.")]
    VerificationCancelled,

    #[error("'{path}' has {count} frame(s), so there is no frame {}.", index + 1)]
    FrameOutOfRange {
        path: String,
        index: usize,
        count: usize,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageAxis {
    Wide,
    Tall,
}

impl fmt::Display for ImageAxis {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ImageAxis::Wide => "wide",
            ImageAxis::Tall => "tall",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageMemoryDetail {
    HeaderTooBig {
        width: u32,
        height: u32,
        size: String,
        limit: String,
    },
    DecoderLimits {
        max_dimension: String,
        max_alloc: String,
        message: String,
    },
    SvgLayersTooBig {
        width: u32,
        height: u32,
        layers: u64,
        size: String,
        limit: String,
    },
    Charged {
        stage: String,
        required: u64,
        limit: u64,
    },
}

impl fmt::Display for ImageMemoryDetail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ImageMemoryDetail::HeaderTooBig {
                width,
                height,
                size,
                limit,
            } => write!(
                f,
                "its header declares {width}×{height} pixels (~{size} decoded) — \
                 above the {limit} safety limit. Convert a smaller image instead."
            ),
            ImageMemoryDetail::DecoderLimits {
                max_dimension,
                max_alloc,
                message,
            } => write!(
                f,
                "the decoder refused it against Iqleb's limits \
                 ({max_dimension} per axis, {max_alloc} of working memory): {message}"
            ),
            ImageMemoryDetail::SvgLayersTooBig {
                width,
                height,
                layers,
                size,
                limit,
            } => write!(
                f,
                "drawing it at {width}×{height} pixels holds up to {layers} full-size layers \
                 at once (~{size}) — above the {limit} safety limit. Convert a smaller SVG \
                 or one with fewer nested transparency, mask, clip and filter groups."
            ),
            ImageMemoryDetail::Charged {
                stage,
                required,
                limit,
            } => write!(
                f,
                "{stage} requires {} MiB; limit is {} MiB",
                required.div_ceil(1024 * 1024),
                limit / (1024 * 1024)
            ),
        }
    }
}
