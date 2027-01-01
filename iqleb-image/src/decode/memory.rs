use std::io::Cursor;

use super::open::{invalid_data, open_memory, MEMORY_SOURCE};
use super::DecodedImage;
use crate::guard;
use crate::ImageError;

pub fn decode_from_memory(bytes: &[u8]) -> Result<DecodedImage, ImageError> {
    if crate::qoi::matches_signature(bytes) {
        return crate::qoi::decode_memory(bytes);
    }
    if let Some(format) = crate::icon::matches_signature(bytes) {
        return crate::icon::decode_memory(bytes, format);
    }
    decode_bytes(bytes).or_else(|error| {
        let cut = matches!(&error, ImageError::InvalidImageData { source, .. } if crate::ends_early(source));
        let format = image::guess_format(bytes).ok().filter(|_| cut);
        match format.and_then(|format| crate::end_supply::completed(bytes, format)) {
            Some(whole) => decode_bytes(&whole).map_err(|_| error),
            None => Err(error),
        }
    })
}

fn memory_failure(source: image::ImageError) -> ImageError {
    let invalid = invalid_data("TIFF");
    guard::limit_rejection(source, MEMORY_SOURCE, &invalid)
}

fn decode_bytes(bytes: &[u8]) -> Result<DecodedImage, ImageError> {
    let lossless = crate::tiff_pages::lossless_in_memory(bytes)
        .map_err(|source| memory_failure(source.into()))?;
    let bytes = lossless.as_deref().unwrap_or(bytes);
    let trimmed = crate::tiff_pages::trimmed_in_memory(bytes);
    let bytes = trimmed.as_deref().unwrap_or(bytes);
    let (reader, format, trailing) = open_memory(bytes)?;
    let is_tiff = reader.format() == Some(image::ImageFormat::Tiff);
    let mut tiff_decoder = is_tiff
        .then(|| tiff::decoder::Decoder::new(Cursor::new(bytes)).ok())
        .flatten();
    if tiff_decoder
        .as_mut()
        .is_some_and(|decoder| crate::tiff_pages::lsb_first(decoder).unwrap_or(false))
    {
        return Err(ImageError::UnsupportedTiffPage {
            path: MEMORY_SOURCE.to_string(),
            page: 1,
            variant: "FillOrder 2 is unsupported in memory".to_string(),
        });
    }
    if let Some(variant) = tiff_decoder
        .as_mut()
        .and_then(|decoder| crate::tiff_pages::sparse_chunk(decoder).ok().flatten())
    {
        return Err(ImageError::UnsupportedTiffPage {
            path: MEMORY_SOURCE.to_string(),
            page: 1,
            variant,
        });
    }
    if let Some(source) = tiff_decoder
        .as_mut()
        .and_then(|decoder| crate::tiff_pages::jpeg_data_error(decoder, &mut Cursor::new(bytes)))
    {
        return Err(memory_failure(source.into()));
    }
    if let Some(variant) = tiff_decoder.as_mut().and_then(|decoder| {
        crate::tiff_pages::unsupported_jpeg_frame(decoder, || Ok(Cursor::new(bytes)))
            .ok()
            .flatten()
    }) {
        return Err(ImageError::UnsupportedTiffPage {
            path: MEMORY_SOURCE.to_string(),
            page: 1,
            variant,
        });
    }
    if let Some(decoder) = tiff_decoder.as_mut() {
        if crate::tiff_pages::multi_scan_jpeg(decoder, || Ok(Cursor::new(bytes))).unwrap_or(false) {
            return Err(ImageError::UnsupportedTiffPage {
                path: MEMORY_SOURCE.to_string(),
                page: 1,
                variant: crate::tiff_pages::MULTI_SCAN_JPEG.to_string(),
            });
        }
    }
    if tiff_decoder
        .as_mut()
        .is_some_and(|decoder| crate::tiff_pages::old_style_jpeg(decoder).unwrap_or(false))
    {
        return Err(ImageError::UnsupportedTiffPage {
            path: MEMORY_SOURCE.to_string(),
            page: 1,
            variant: crate::tiff_pages::OLD_STYLE_JPEG.to_string(),
        });
    }
    if let Some(decoder) = tiff_decoder.as_mut() {
        if crate::tiff_pages::old_style_lzw(decoder, || Ok(Cursor::new(bytes))).unwrap_or(false) {
            return Err(ImageError::UnsupportedTiffPage {
                path: MEMORY_SOURCE.to_string(),
                page: 1,
                variant: crate::tiff_pages::OLD_STYLE_LZW.to_string(),
            });
        }
    }
    let tiff_icc = tiff_decoder
        .as_mut()
        .and_then(crate::tiff_pages::icc_profile);
    if let Some(decoded) = tiff_decoder
        .as_mut()
        .and_then(|decoder| crate::tiff_pages::ycbcr_in_memory(decoder, bytes, MEMORY_SOURCE))
    {
        return match decoded {
            Ok(image) => Ok(image.with_icc_profile(tiff_icc)),
            Err(ImageError::InvalidImage { source, .. }) => Err(invalid_data(format)(source)),
            Err(error) => Err(error),
        };
    }
    let colour = tiff_decoder
        .as_mut()
        .and_then(|decoder| decoder.colortype().ok());
    let invalid = |source| {
        if is_tiff {
            crate::tiff_pages::memory_error(MEMORY_SOURCE, format, colour, source)
        } else {
            invalid_data(format)(source)
        }
    };
    let (image, icc, _, camera_data) =
        guard::decode_with(reader, MEMORY_SOURCE, invalid, trailing.orientation, true)?;
    Ok(DecodedImage::from_dynamic(image)
        .with_icc_profile(icc.or(tiff_icc))
        .with_camera_data(camera_data || trailing.camera_data))
}
