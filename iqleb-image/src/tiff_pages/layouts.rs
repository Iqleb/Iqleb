use std::path::Path;

use tiff::tags::Tag;
use tiff::ColorType;

use super::{walk, Locator};
use crate::{FrameLayout, ImageError};

const PALETTE: u16 = 3;

pub(crate) fn page_layouts(path: &Path) -> Result<Vec<FrameLayout>, ImageError> {
    let mut layouts = Vec::new();
    walk(path, |_, page| {
        if let Ok((locator, _)) = page {
            if let Ok((width, height)) = locator.dimensions() {
                let (channels, bits) = samples(locator);
                layouts.push(FrameLayout {
                    width,
                    height,
                    channels,
                    sample_bytes: bits.div_ceil(8),
                    frames: 1,
                });
            }
        }
        None::<()>
    })?
    .ok();
    Ok(layouts)
}

fn samples(locator: &mut Locator) -> (u8, u8) {
    match locator.colortype() {
        Ok(ColorType::Gray(bits)) => (1, bits),
        Ok(ColorType::RGB(bits) | ColorType::YCbCr(bits)) => (3, bits),
        Ok(ColorType::RGBA(bits) | ColorType::CMYK(bits)) => (4, bits),
        _ => match locator.find_tag_unsigned::<u16>(Tag::PhotometricInterpretation) {
            Ok(Some(PALETTE)) => (3, 16),
            _ => (4, 32),
        },
    }
}
