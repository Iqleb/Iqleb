use std::io::{Seek, Write};

use image::DynamicImage;
use tiff::decoder::ifd::Entry;
use tiff::encoder::colortype::{self, ColorType as TiffColorType};
use tiff::encoder::{Rational, TiffEncoder, TiffKindStandard, TiffValue};
use tiff::tags::{CompressionMethod, ExtraSamples, ResolutionUnit, Tag, Type};
use tiff::Directory;

use super::{encodable, kept_profile};
use crate::{DecodedImage, EncodeFormat, ImageError, Resolution};
pub(super) fn encode_tiff<W: Write + Seek>(
    image: &DecodedImage,
    w: &mut W,
) -> Result<(), ImageError> {
    let converted = encodable(EncodeFormat::Tiff, image.inner());
    let profile = kept_profile(EncodeFormat::Tiff, image);
    let resolution = image.resolution();
    let (width, height) = (converted.width(), converted.height());
    let written = match &*converted {
        DynamicImage::ImageLuma8(p) => {
            write_page::<colortype::Gray8, _>(w, width, height, p, false, profile, resolution)
        }
        DynamicImage::ImageLuma16(p) => {
            write_page::<colortype::Gray16, _>(w, width, height, p, false, profile, resolution)
        }
        DynamicImage::ImageRgb8(p) => {
            write_page::<colortype::RGB8, _>(w, width, height, p, false, profile, resolution)
        }
        DynamicImage::ImageRgb16(p) => {
            write_page::<colortype::RGB16, _>(w, width, height, p, false, profile, resolution)
        }
        DynamicImage::ImageRgb32F(p) => {
            write_page::<colortype::RGB32Float, _>(w, width, height, p, false, profile, resolution)
        }
        DynamicImage::ImageRgba8(p) => {
            write_page::<colortype::RGB8, _>(w, width, height, p, true, profile, resolution)
        }
        DynamicImage::ImageRgba16(p) => {
            write_page::<colortype::RGB16, _>(w, width, height, p, true, profile, resolution)
        }
        DynamicImage::ImageRgba32F(p) => {
            write_page::<colortype::RGB32Float, _>(w, width, height, p, true, profile, resolution)
        }
        other => {
            return Err(ImageError::EncodeFailed {
                format: EncodeFormat::Tiff.label(),
                source: image::ImageError::Unsupported(
                    image::error::UnsupportedError::from_format_and_kind(
                        image::ImageFormat::Tiff.into(),
                        image::error::UnsupportedErrorKind::Color(other.color().into()),
                    ),
                ),
            })
        }
    };
    written.map_err(|error| ImageError::EncodeFailed {
        format: EncodeFormat::Tiff.label(),
        source: match error {
            tiff::TiffError::IoError(error) => image::ImageError::IoError(error),
            error => image::ImageError::Encoding(image::error::EncodingError::new(
                image::ImageFormat::Tiff.into(),
                error,
            )),
        },
    })
}

const MAX_CHANNELS: usize = 5;

fn write_page<C: TiffColorType, W: Write + Seek>(
    w: &mut W,
    width: u32,
    height: u32,
    samples: &[C::Inner],
    unassociated_alpha: bool,
    profile: Option<&[u8]>,
    resolution: Option<Resolution>,
) -> tiff::TiffResult<()>
where
    [C::Inner]: TiffValue,
{
    let alpha = usize::from(unassociated_alpha);
    let channels = C::BITS_PER_SAMPLE.len() + alpha;
    let row_samples = width as usize * channels;
    let rows_per_strip = 1_000_000_usize.div_ceil(row_samples * std::mem::size_of::<C::Inner>());
    let mut bits = C::BITS_PER_SAMPLE.to_vec();
    bits.resize(channels.min(MAX_CHANNELS), C::BITS_PER_SAMPLE[0]);
    let mut formats: Vec<u16> = C::SAMPLE_FORMAT.iter().map(|f| f.to_u16()).collect();
    formats.resize(channels.min(MAX_CHANNELS), formats[0]);
    let mut offsets = Vec::new();
    let mut counts = Vec::new();
    let mut encoder = TiffEncoder::new(w)?;
    let mut directory = encoder.image_directory()?;
    for strip in samples.chunks(rows_per_strip * row_samples) {
        offsets.push(u32::try_from(directory.write_data(strip)?)?);
        counts.push(u32::try_from(std::mem::size_of_val(strip))?);
    }
    pad_to_word(
        &mut directory,
        u64::from(offsets[offsets.len() - 1] + counts[counts.len() - 1]),
    )?;
    directory.write_tag(Tag::ImageWidth, width)?;
    directory.write_tag(Tag::ImageLength, height)?;
    directory.write_tag(Tag::Compression, CompressionMethod::None.to_u16())?;
    directory.write_tag(Tag::PhotometricInterpretation, C::TIFF_VALUE.to_u16())?;
    directory.write_tag(Tag::RowsPerStrip, rows_per_strip as u32)?;
    directory.write_tag(Tag::SamplesPerPixel, channels as u16)?;
    let (x_resolution, y_resolution, unit) = match resolution {
        Some(found) => (
            thousandths(found.x),
            thousandths(found.y),
            ResolutionUnit::Inch,
        ),
        None => (
            Rational { n: 1, d: 1 },
            Rational { n: 1, d: 1 },
            ResolutionUnit::None,
        ),
    };
    directory.write_tag(Tag::XResolution, x_resolution)?;
    directory.write_tag(Tag::YResolution, y_resolution)?;
    directory.write_tag(Tag::ResolutionUnit, unit.to_u16())?;
    directory.write_tag(Tag::BitsPerSample, &bits[..])?;
    directory.write_tag(Tag::SampleFormat, &formats[..])?;
    directory.write_tag(Tag::StripOffsets, &offsets[..])?;
    directory.write_tag(Tag::StripByteCounts, &counts[..])?;
    if unassociated_alpha {
        directory.write_tag(
            Tag::ExtraSamples,
            &[ExtraSamples::UnassociatedAlpha.to_u16()][..],
        )?;
    }
    if let Some(profile) = profile {
        let offset = directory.write_data(profile)?;
        pad_to_word(&mut directory, offset + profile.len() as u64)?;
        let entry = Entry::new(
            Type::BYTE,
            u32::try_from(profile.len())?,
            u32::try_from(offset)?.to_ne_bytes(),
        );
        directory.extend_from(&Directory::from_iter([(Tag::IccProfile, entry)]));
    }
    directory.finish()
}

fn pad_to_word<W: Write + Seek>(
    directory: &mut tiff::encoder::DirectoryEncoder<'_, W, TiffKindStandard>,
    end: u64,
) -> tiff::TiffResult<()> {
    if end % 2 == 1 {
        directory.write_data(&[0u8][..])?;
    }
    Ok(())
}

fn thousandths(value: f64) -> Rational {
    Rational {
        n: (value * 1000.0).round() as u32,
        d: 1000,
    }
}
