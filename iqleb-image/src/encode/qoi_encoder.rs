use std::io::Write;

use super::encodable;
use crate::{DecodedImage, EncodeFormat, ImageError};
pub(super) fn encode_qoi<W: Write>(image: &DecodedImage, w: &mut W) -> Result<(), ImageError> {
    crate::qoi::encode(&encodable(EncodeFormat::Qoi, image.inner()), w).map_err(|source| {
        ImageError::EncodeFailed {
            format: EncodeFormat::Qoi.label(),
            source: image::ImageError::IoError(source),
        }
    })
}
