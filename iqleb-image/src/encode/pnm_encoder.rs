use std::io::Write;

use image::{ColorType, DynamicImage};

use super::encodable;
use crate::{DecodedImage, EncodeFormat, ImageError};

fn header(color: ColorType, width: u32, height: u32) -> String {
    let maxval: u32 = if color.bytes_per_pixel() / color.channel_count() == 2 {
        65_535
    } else {
        255
    };
    match color {
        ColorType::L8 | ColorType::L16 => format!("P5\n{width} {height}\n{maxval}\n"),
        ColorType::Rgb8 | ColorType::Rgb16 => format!("P6\n{width} {height}\n{maxval}\n"),
        _ => {
            let (depth, tuple) = if color.has_color() {
                (4, "RGB_ALPHA")
            } else {
                (2, "GRAYSCALE_ALPHA")
            };
            format!(
                "P7\nWIDTH {width}\nHEIGHT {height}\nDEPTH {depth}\nMAXVAL {maxval}\nTUPLTYPE {tuple}\nENDHDR\n"
            )
        }
    }
}

fn write(image: &DynamicImage, w: &mut impl Write) -> std::io::Result<()> {
    let color = image.color();
    w.write_all(header(color, image.width(), image.height()).as_bytes())?;
    let samples = image.as_bytes();
    if color.bytes_per_pixel() == color.channel_count() {
        return w.write_all(samples);
    }
    let row_bytes = image.width() as usize * usize::from(color.bytes_per_pixel());
    let mut row = Vec::new();
    for source in samples.chunks(row_bytes) {
        row.clear();
        row.extend(
            source
                .as_chunks::<2>()
                .0
                .iter()
                .flat_map(|pair| u16::from_ne_bytes([pair[0], pair[1]]).to_be_bytes()),
        );
        w.write_all(&row)?;
    }
    Ok(())
}

pub(super) fn encode_pnm<W: Write>(image: &DecodedImage, w: &mut W) -> Result<(), ImageError> {
    write(&encodable(EncodeFormat::Pnm, image.inner()), w).map_err(|source| {
        ImageError::EncodeFailed {
            format: EncodeFormat::Pnm.label(),
            source: image::ImageError::IoError(source),
        }
    })
}
