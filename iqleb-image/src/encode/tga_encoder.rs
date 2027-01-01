use std::io::Write;

use image::codecs::tga::TgaEncoder;
use image::ImageResult;

use super::encodable;
use crate::{DecodedImage, EncodeFormat, ImageError};

const FOOTER: &[u8; 26] = b"\0\0\0\0\0\0\0\0TRUEVISION-XFILE.\0";
const HEADER_BYTES: usize = 18;
const HEIGHT_BYTES: std::ops::Range<usize> = 14..16;

pub(super) fn encode_tga<W: Write>(image: &DecodedImage, w: &mut W) -> Result<(), ImageError> {
    encode_rows(&encodable(EncodeFormat::Tga, image.inner()), w)
        .and_then(|()| Ok(w.write_all(FOOTER)?))
        .map_err(|source| ImageError::EncodeFailed {
            format: EncodeFormat::Tga.label(),
            source,
        })
}

fn encode_rows<W: Write>(image: &image::DynamicImage, w: &mut W) -> ImageResult<()> {
    let (width, height) = (image.width(), image.height());
    let height = match u16::try_from(height) {
        Ok(height) if width > 0 && height > 0 => height,
        _ => return image.write_with_encoder(TgaEncoder::new(w)),
    };
    let color = image.color();
    let row_bytes = width as usize * usize::from(color.bytes_per_pixel());
    let mut encoded = Vec::new();
    for (index, row) in image.as_bytes().chunks_exact(row_bytes).enumerate() {
        encoded.clear();
        TgaEncoder::new(&mut encoded).encode(row, width, 1, color.into())?;
        if index == 0 {
            encoded[HEIGHT_BYTES].copy_from_slice(&height.to_le_bytes());
            w.write_all(&encoded)?;
        } else {
            w.write_all(&encoded[HEADER_BYTES..])?;
        }
    }
    Ok(())
}
