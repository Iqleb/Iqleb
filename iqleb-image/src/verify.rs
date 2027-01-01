use std::path::Path;

use image::{ColorType, DynamicImage};

use crate::decode::{decode_path_as, read_header_path_as};
use crate::encode::{kept_profile, preserves};
use crate::{DecodeFormat, DecodedImage, EncodeFormat, ImageError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerificationLevel {
    SampleExact,
    Structural,
}

impl VerificationLevel {
    pub fn label(self) -> &'static str {
        match self {
            VerificationLevel::SampleExact => "sample-exact",
            VerificationLevel::Structural => "structural",
        }
    }
}

pub fn verification_level(format: EncodeFormat, image: &DecodedImage) -> VerificationLevel {
    if preserves(format, image) {
        VerificationLevel::SampleExact
    } else {
        VerificationLevel::Structural
    }
}

pub fn verify_encoded(
    format: EncodeFormat,
    expected: &DecodedImage,
    path: &Path,
    cancelled: impl Fn() -> bool,
) -> Result<VerificationLevel, ImageError> {
    let level = verification_level(format, expected);
    let decode_format = DecodeFormat::from(format);
    let header = read_header_path_as(path, decode_format)?;
    if (header.width, header.height) != (expected.width(), expected.height()) {
        return Err(mismatch(
            level,
            format!(
                "the output is {}×{} px but the converted image is {}×{} px",
                header.width,
                header.height,
                expected.width(),
                expected.height()
            ),
        ));
    }
    if cancelled() {
        return Err(ImageError::VerificationCancelled);
    }
    let actual = decode_path_as(path, decode_format)?;
    if level == VerificationLevel::Structural {
        return Ok(level);
    }
    if let Some(profile) = kept_profile(format, expected) {
        if actual.icc_profile() != Some(profile) {
            return Err(mismatch(
                level,
                "the output's colour profile differs from the converted image's".to_string(),
            ));
        }
    }
    first_difference(expected.inner(), actual.inner(), &cancelled)?.map_or(Ok(level), |(x, y)| {
        Err(mismatch(
            level,
            format!("the output differs from the converted image at pixel ({x}, {y})"),
        ))
    })
}

pub fn check_encoded(
    format: EncodeFormat,
    path: &Path,
    cancelled: impl Fn() -> bool,
) -> Result<usize, ImageError> {
    let format = DecodeFormat::from(format);
    read_header_path_as(path, format)?;
    let frames = crate::frames::count_as(path, format)?;
    if cancelled() {
        return Err(ImageError::VerificationCancelled);
    }
    decode_path_as(path, format)?;
    Ok(frames)
}

fn mismatch(level: VerificationLevel, detail: String) -> ImageError {
    ImageError::VerificationMismatch {
        level: level.label(),
        detail,
    }
}

fn first_difference(
    expected: &DynamicImage,
    actual: &DynamicImage,
    cancelled: &impl Fn() -> bool,
) -> Result<Option<(u32, u32)>, ImageError> {
    let float = [expected, actual]
        .iter()
        .any(|image| matches!(image.color(), ColorType::Rgb32F | ColorType::Rgba32F));
    let (width, height) = (expected.width(), expected.height());
    for y in 0..height {
        if cancelled() {
            return Err(ImageError::VerificationCancelled);
        }
        let want = expected.crop_imm(0, y, width, 1);
        let got = actual.crop_imm(0, y, width, 1);
        let at = if float {
            first_sample(&want.to_rgba32f().into_raw(), &got.to_rgba32f().into_raw())
        } else {
            first_sample(&want.to_rgba16().into_raw(), &got.to_rgba16().into_raw())
        };
        if let Some(sample) = at {
            return Ok(Some(((sample / 4) as u32, y)));
        }
    }
    Ok(None)
}

fn first_sample<T: Copy + ToBits>(want: &[T], got: &[T]) -> Option<usize> {
    want.iter()
        .zip(got)
        .position(|(a, b)| a.to_bits() != b.to_bits())
}

trait ToBits {
    fn to_bits(self) -> u32;
}

impl ToBits for u16 {
    fn to_bits(self) -> u32 {
        u32::from(self)
    }
}

impl ToBits for f32 {
    fn to_bits(self) -> u32 {
        f32::to_bits(self)
    }
}
