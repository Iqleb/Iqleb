use std::io::{Read, Seek};

use tiff::decoder::ifd::Value;
use tiff::decoder::Decoder;
use tiff::tags::Tag;

pub(crate) enum Direct {
    Palette {
        bits: u16,
        map: Vec<u16>,
    },
    Float {
        samples: u16,
        associated: bool,
    },
    AssociatedRgba {
        planar: bool,
    },
    GreyAlpha {
        bits: u16,
        associated: bool,
    },
    PackedGrey {
        bits: u16,
    },
    IntegerGrey,
    Interleaved {
        samples: u16,
        keep: usize,
        cmyk: bool,
        associated: bool,
    },
    SpareFloat {
        samples: u16,
        keep: usize,
        associated: bool,
    },
    Refused(String),
    YCbCr {
        coefficients: [f32; 3],
        reference: [f32; 6],
    },
}

fn sample_bits<R: Read + Seek>(locator: &mut Decoder<R>) -> tiff::TiffResult<u16> {
    Ok(locator
        .find_tag_unsigned_vec::<u16>(Tag::BitsPerSample)?
        .and_then(|bits| bits.first().copied())
        .unwrap_or(1))
}

pub(crate) fn working_bytes<R: Read + Seek>(
    locator: &mut Decoder<R>,
    layout: &Direct,
) -> tiff::TiffResult<u64> {
    let (width, height) = locator.dimensions()?;
    let bits = u64::from(sample_bits(locator)?);
    Ok(working_bytes_of(width, height, layout, bits))
}

pub(crate) fn working_bytes_of(width: u32, height: u32, layout: &Direct, bits: u64) -> u64 {
    (u64::from(width) * u64::from(height))
        .saturating_mul(working_bits_per_pixel(layout, bits))
        .div_ceil(8)
}

pub(crate) fn working_bits_per_pixel(layout: &Direct, bits: u64) -> u64 {
    let float = 32;
    let widened = bits + if bits == 32 { 0 } else { float };
    match layout {
        Direct::Palette { bits, .. } => u64::from(*bits) + 24,
        Direct::Float { samples, .. } => {
            let samples = u64::from(*samples);
            let rebuilt = if samples == 1 {
                4 * float
            } else {
                samples * float
            };
            (samples * widened).max(rebuilt)
        }
        Direct::SpareFloat { samples, keep, .. } => {
            let keep = *keep as u64;
            ((u64::from(*samples) + keep) * bits).max(keep * widened)
        }
        Direct::AssociatedRgba { planar } => bits * 4 * (1 + u64::from(*planar)),
        Direct::GreyAlpha { .. } => bits * 2,
        Direct::PackedGrey { bits } => u64::from(*bits) + 8,
        Direct::IntegerGrey => bits + if bits == 8 { 8 } else { 16 },
        Direct::Interleaved {
            samples,
            keep,
            cmyk,
            ..
        } => bits * (u64::from(*samples) + if *cmyk { 3 } else { *keep as u64 }),
        Direct::YCbCr { .. } => 48,
        Direct::Refused(_) => 0,
    }
}

pub(crate) fn direct_layout<R: Read + Seek>(
    locator: &mut Decoder<R>,
) -> tiff::TiffResult<Option<Direct>> {
    let photometric = locator.get_tag_unsigned::<u16>(Tag::PhotometricInterpretation)?;
    let samples = locator
        .find_tag_unsigned::<u16>(Tag::SamplesPerPixel)?
        .unwrap_or(1);
    let bits = sample_bits(locator)?;
    let format = locator
        .find_tag_unsigned_vec::<u16>(Tag::SampleFormat)?
        .and_then(|formats| formats.first().copied())
        .unwrap_or(1);
    let extras = locator
        .find_tag_unsigned_vec::<u16>(Tag::ExtraSamples)?
        .unwrap_or_default();
    let alpha = matches!(extras.as_slice(), [1 | 2]);
    let associated = extras.first() == Some(&1);
    let keep = 3 + usize::from(matches!(extras.first(), Some(1 | 2)));
    let chunky = locator.find_tag_unsigned::<u16>(Tag::PlanarConfiguration)? != Some(2);
    let jpeg = locator.find_tag_unsigned::<u16>(Tag::Compression)? == Some(7);

    if !chunky && samples > 1 && locator.find_tag(Tag::TileOffsets)?.is_some() {
        return Ok(Some(Direct::Refused(
            "tiles stored as separate planes are unsupported".to_string(),
        )));
    }
    if photometric == 2 && jpeg && samples == 4 && extras.len() == 1 && keep == 3 {
        let (width, _) = locator.dimensions()?;
        let tile = locator.find_tag_unsigned::<u32>(Tag::TileWidth)?;
        if tile.is_some_and(|tile| tile != 0 && width > tile && !width.is_multiple_of(tile)) {
            return Ok(Some(Direct::Refused(
                "JPEG-compressed tiles with a spare sample are unsupported when the tiles do not fit the width".to_string(),
            )));
        }
    }

    Ok(match (photometric, samples, bits, format) {
        (3, 1, 1 | 2 | 4 | 8 | 16, 1) => {
            let map = locator.get_tag_u16_vec(Tag::ColorMap)?;
            if map.len() != 3 << bits {
                return Err(tiff::TiffFormatError::InconsistentSizesEncountered.into());
            }
            Some(Direct::Palette { bits, map })
        }
        (2, 4.., 16 | 32 | 64, 3)
            if chunky
                && !jpeg
                && extras.len() + 3 == usize::from(samples)
                && usize::from(samples) > keep =>
        {
            Some(Direct::SpareFloat {
                samples,
                keep,
                associated,
            })
        }
        (0 | 1, 1, 16 | 32 | 64, 3) => Some(Direct::Float {
            samples,
            associated: false,
        }),
        (2, 3 | 4, 16 | 64, 3) if chunky => Some(Direct::Float {
            samples,
            associated: associated && samples == 4,
        }),
        (2, 4, 32, 3) if associated && chunky => Some(Direct::Float {
            samples,
            associated,
        }),
        (2, 3 | 4, 32, 1) => Some(Direct::Refused(
            "Unhandled TIFF sample format 1 for 32 bits".to_string(),
        )),
        (2, 4, 8 | 16, 1) if associated => Some(Direct::AssociatedRgba { planar: !chunky }),
        (2, 4.., 8 | 16, 1) | (2, 4.., 32, 3) if associated && !chunky => Some(Direct::Refused(
            "associated alpha in separate planes with these samples is unsupported".to_string(),
        )),
        (2, 4.., 8 | 16, 1)
            if chunky
                && !jpeg
                && extras.len() + 3 == usize::from(samples)
                && usize::from(samples) > keep =>
        {
            Some(Direct::Interleaved {
                samples,
                keep,
                cmyk: false,
                associated,
            })
        }
        (5, 5.., 8 | 16, 1)
            if chunky
                && !jpeg
                && extras.len() + 4 == usize::from(samples)
                && !matches!(extras.first(), Some(1 | 2)) =>
        {
            Some(Direct::Interleaved {
                samples,
                keep: 4,
                cmyk: true,
                associated: false,
            })
        }
        (1, 2, 8 | 16, 1) if alpha && chunky => Some(Direct::GreyAlpha { bits, associated }),
        (0 | 1, 1, 2 | 4, 1) => Some(Direct::PackedGrey { bits }),
        (0, 1, 32 | 64, 1) => Some(Direct::Refused(format!(
            "WhiteIsZero with {bits}-bit integer samples is unsupported"
        ))),
        (1, 1, 32 | 64, 1) | (0 | 1, 1, 8 | 16 | 32 | 64, 2) => Some(Direct::IntegerGrey),
        (6, 3, 8, 1) if chunky && jpeg => {
            let coefficients = tag_floats(locator, 0x0211, [0.299, 0.587, 0.114])?;
            let reference = tag_floats(locator, 0x0214, [0., 255., 128., 255., 128., 255.])?;
            let usable = coefficients.iter().chain(&reference).all(|v| v.is_finite())
                && coefficients[1] > 0.
                && reference[0] != reference[1]
                && reference[2] != reference[3]
                && reference[4] != reference[5];
            if !usable {
                return Err(
                    tiff::TiffFormatError::InvalidTagValueType(Tag::Unknown(0x0214)).into(),
                );
            }
            Some(Direct::YCbCr {
                coefficients,
                reference,
            })
        }
        _ => None,
    })
}

fn tag_floats<R: Read + Seek, const N: usize>(
    locator: &mut Decoder<R>,
    tag: u16,
    default: [f32; N],
) -> tiff::TiffResult<[f32; N]> {
    match locator.find_tag(Tag::Unknown(tag))? {
        None => Ok(default),
        Some(value) => {
            let values = match value {
                Value::List(values) => values,
                single => vec![single],
            };
            values
                .into_iter()
                .map(tag_number)
                .collect::<tiff::TiffResult<Vec<_>>>()?
                .try_into()
                .map_err(|_| tiff::TiffFormatError::InconsistentSizesEncountered.into())
        }
    }
}

fn tag_number(value: Value) -> tiff::TiffResult<f32> {
    Ok(match value {
        Value::Float(number) => number,
        Value::Double(number) => number as f32,
        Value::Rational(numerator, denominator) => numerator as f32 / denominator as f32,
        Value::SRational(numerator, denominator) => numerator as f32 / denominator as f32,
        _ => return Err(tiff::TiffFormatError::InvalidTypeForTag.into()),
    })
}
