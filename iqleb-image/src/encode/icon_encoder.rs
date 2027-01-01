use std::io::{self, Write};

use super::encode_png;
use crate::icon::{ICNS_PNG_TYPES, MAX_ICON_ENTRIES};
use crate::{DecodedImage, EncodeFormat, ImageError};

struct Payload {
    width: u32,
    height: u32,
    bits: u16,
    png: Vec<u8>,
}

fn failed(format: EncodeFormat, source: io::Error) -> ImageError {
    ImageError::EncodeFailed {
        format: format.label(),
        source: image::ImageError::IoError(source),
    }
}

fn length(count: usize) -> io::Result<u32> {
    u32::try_from(count).map_err(|_| io::ErrorKind::OutOfMemory.into())
}

fn payload(image: &DecodedImage) -> Result<Payload, ImageError> {
    let mut png = Vec::new();
    encode_png(&image.clone().with_icc_profile(None), None, &mut png)?;
    let color = match image.inner().color() {
        image::ColorType::Rgb32F => image::ColorType::Rgb16,
        image::ColorType::Rgba32F => image::ColorType::Rgba16,
        color => color,
    };
    Ok(Payload {
        width: image.width(),
        height: image.height(),
        bits: color.bits_per_pixel(),
        png,
    })
}

pub fn encode_icon_set<W: Write>(
    format: EncodeFormat,
    images: &[&DecodedImage],
    w: &mut W,
) -> Result<(), ImageError> {
    if images.len() > MAX_ICON_ENTRIES {
        return Err(ImageError::IconTooManyImages {
            format: format.label(),
            count: images.len(),
            limit: MAX_ICON_ENTRIES,
        });
    }
    let mut payloads = Vec::new();
    for image in images {
        crate::check_target_dimensions(format, image.width(), image.height())?;
        payloads.push(payload(image)?);
    }
    payloads.sort_by_key(|entry| {
        (
            u64::from(entry.width) * u64::from(entry.height),
            entry.width,
        )
    });
    if let Some(pair) = payloads
        .windows(2)
        .find(|pair| (pair[0].width, pair[0].height) == (pair[1].width, pair[1].height))
    {
        return Err(ImageError::IconSizeRepeated {
            format: format.label(),
            width: pair[0].width,
            height: pair[0].height,
        });
    }
    let written = match format {
        EncodeFormat::Ico => write_ico(&payloads, w),
        _ => write_icns(&payloads, w),
    };
    written.map_err(|source| failed(format, source))
}

fn write_ico(payloads: &[Payload], w: &mut impl Write) -> io::Result<()> {
    w.write_all(&[0, 0, 1, 0])?;
    w.write_all(
        &u16::try_from(payloads.len())
            .unwrap_or(u16::MAX)
            .to_le_bytes(),
    )?;
    let mut offset = 6 + 16 * payloads.len();
    for entry in payloads {
        let side = |pixels: u32| if pixels >= 256 { 0 } else { pixels as u8 };
        w.write_all(&[side(entry.width), side(entry.height), 0, 0])?;
        w.write_all(&1u16.to_le_bytes())?;
        w.write_all(&entry.bits.to_le_bytes())?;
        w.write_all(&length(entry.png.len())?.to_le_bytes())?;
        w.write_all(&length(offset)?.to_le_bytes())?;
        offset += entry.png.len();
    }
    payloads
        .iter()
        .try_for_each(|entry| w.write_all(&entry.png))
}

fn write_icns(payloads: &[Payload], w: &mut impl Write) -> io::Result<()> {
    let total = 8 + payloads
        .iter()
        .map(|entry| 8 + entry.png.len())
        .sum::<usize>();
    w.write_all(b"icns")?;
    w.write_all(&length(total)?.to_be_bytes())?;
    for entry in payloads {
        let (tag, _) = ICNS_PNG_TYPES
            .iter()
            .find(|(_, side)| *side == entry.width)
            .ok_or(io::ErrorKind::InvalidInput)?;
        w.write_all(tag)?;
        w.write_all(&length(8 + entry.png.len())?.to_be_bytes())?;
        w.write_all(&entry.png)?;
    }
    Ok(())
}
