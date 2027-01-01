use std::io::{Seek, SeekFrom, Write};

use super::encodable;
use crate::{DecodedImage, EncodeFormat, ImageError};
pub(super) fn encode_bmp<W: Write + Seek>(
    image: &DecodedImage,
    w: &mut W,
) -> Result<(), ImageError> {
    let failed = |source: image::ImageError| ImageError::EncodeFailed {
        format: EncodeFormat::Bmp.label(),
        source,
    };
    let io_failed = |source| failed(image::ImageError::IoError(source));
    let start = w.stream_position().map_err(io_failed)?;
    encodable(EncodeFormat::Bmp, image.inner())
        .write_to(&mut *w, image::ImageFormat::Bmp)
        .map_err(failed)?;
    let Some(resolution) = image.resolution() else {
        return Ok(());
    };
    let end = w.stream_position().map_err(io_failed)?;
    let (x, y) = resolution.per_metre();
    w.seek(SeekFrom::Start(start + 38)).map_err(io_failed)?;
    w.write_all(&x.to_le_bytes()).map_err(io_failed)?;
    w.write_all(&y.to_le_bytes()).map_err(io_failed)?;
    w.seek(SeekFrom::Start(end)).map_err(io_failed)?;
    Ok(())
}
