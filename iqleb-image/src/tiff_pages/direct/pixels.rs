use image::{DynamicImage, ImageBuffer};
use tiff::decoder::DecodingResult;

pub(crate) fn ycbcr_image(
    width: u32,
    height: u32,
    coefficients: [f32; 3],
    reference: [f32; 6],
    samples: &[u8],
) -> Option<DynamicImage> {
    let [red, green, blue] = coefficients;
    let [y_black, y_white, cb_black, cb_white, cr_black, cr_white] = reference;
    let (y_scale, cb_scale, cr_scale) = (
        255. / (y_white - y_black),
        127. / (cb_white - cb_black),
        127. / (cr_white - cr_black),
    );
    let level = |value: f32| value.round().clamp(0., 255.) as u8;
    let rgb = samples
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|pixel| {
            let y = (f32::from(pixel[0]) - y_black) * y_scale;
            let cb = (f32::from(pixel[1]) - cb_black) * cb_scale;
            let cr = (f32::from(pixel[2]) - cr_black) * cr_scale;
            let r = cr * (2. - 2. * red) + y;
            let b = cb * (2. - 2. * blue) + y;
            let g = (y - blue * b - red * r) / green;
            [level(r), level(g), level(b)]
        })
        .collect();
    ImageBuffer::from_raw(width, height, rgb).map(DynamicImage::ImageRgb8)
}

pub(super) fn interleaved<T: Copy>(planes: &[T]) -> Vec<T> {
    let plane = planes.len() / 4;
    if plane == 0 || !planes.len().is_multiple_of(4) {
        return planes.to_vec();
    }
    (0..plane)
        .flat_map(|index| (0..4).map(move |channel| planes[channel * plane + index]))
        .collect()
}

pub(crate) fn cmyk_to_rgb8(cmyk: [u8; 4]) -> [u8; 3] {
    let kf = 1. - f32::from(cmyk[3]) / 255.;
    [0, 1, 2].map(|channel| ((255. - f32::from(cmyk[channel])) * kf) as u8)
}

pub(crate) fn cmyk_to_rgb16(cmyk: [u16; 4]) -> [u16; 3] {
    let kf = 1. - f32::from(cmyk[3]) / 65535.;
    [0, 1, 2].map(|channel| ((65535. - f32::from(cmyk[channel])) * kf) as u16)
}

pub(super) fn trimmed<T: Copy>(all: &[T], samples: usize, keep: usize) -> Vec<T> {
    all.chunks_exact(samples)
        .flat_map(|pixel| pixel[..keep].iter().copied())
        .collect()
}

pub(super) fn unpacked(
    width: u32,
    height: u32,
    bits: u16,
    packed: &[u8],
) -> impl Iterator<Item = usize> + '_ {
    let (width, bits) = (width as usize, usize::from(bits));
    packed
        .chunks_exact((width * bits).div_ceil(8))
        .take(height as usize)
        .flat_map(move |row| {
            (0..width).map(move |x| {
                usize::from(row[x * bits / 8] >> (8 - bits - x * bits % 8)) & ((1 << bits) - 1)
            })
        })
}

pub(super) fn palette_image(
    width: u32,
    height: u32,
    map: &[u16],
    indices: impl Iterator<Item = usize>,
) -> Option<DynamicImage> {
    let colours = map.len() / 3;
    let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
    for index in indices.map(|index| index & (colours - 1)) {
        rgb.extend([0, 1, 2].map(|channel| (map[channel * colours + index] >> 8) as u8));
    }
    ImageBuffer::from_raw(width, height, rgb).map(DynamicImage::ImageRgb8)
}

pub(super) fn unpremultiplied(channel: u32, alpha: u32, maximum: u32) -> u32 {
    if alpha == 0 {
        0
    } else {
        (u64::from(channel) * u64::from(maximum) / u64::from(alpha)).min(u64::from(maximum)) as u32
    }
}

pub(super) fn straighten_rgba8(samples: &mut [u8]) {
    for pixel in samples.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        for channel in &mut pixel[..3] {
            *channel = unpremultiplied(u32::from(*channel), alpha, 255) as u8;
        }
    }
}

pub(super) fn straighten_rgba16(samples: &mut [u16]) {
    for pixel in samples.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        for channel in &mut pixel[..3] {
            *channel = unpremultiplied(u32::from(*channel), alpha, 65535) as u16;
        }
    }
}

pub(super) fn float_image(
    width: u32,
    height: u32,
    samples: u16,
    associated: bool,
    decoded: DecodingResult,
) -> Option<DynamicImage> {
    let mut values: Vec<f32> = match decoded {
        DecodingResult::F16(values) => values.into_iter().map(f32::from).collect(),
        DecodingResult::F32(values) => values,
        DecodingResult::F64(values) => values.into_iter().map(|value| value as f32).collect(),
        _ => return None,
    };
    if associated {
        for pixel in values.as_chunks_mut::<4>().0 {
            let alpha = pixel[3];
            for channel in &mut pixel[..3] {
                *channel = if alpha > 0. { *channel / alpha } else { 0. };
            }
        }
    }
    match samples {
        1 => ImageBuffer::from_raw(
            width,
            height,
            values.into_iter().flat_map(|level| [level; 3]).collect(),
        )
        .map(DynamicImage::ImageRgb32F),
        3 => ImageBuffer::from_raw(width, height, values).map(DynamicImage::ImageRgb32F),
        _ => ImageBuffer::from_raw(width, height, values).map(DynamicImage::ImageRgba32F),
    }
}

pub(super) fn integer_grey(
    width: u32,
    height: u32,
    decoded: DecodingResult,
) -> Option<DynamicImage> {
    fn clamped<T: Into<i128>>(values: Vec<T>) -> Vec<u16> {
        values
            .into_iter()
            .map(|value| value.into().clamp(0, i128::from(u16::MAX)) as u16)
            .collect()
    }
    let levels = match decoded {
        DecodingResult::I8(values) => {
            return ImageBuffer::from_raw(
                width,
                height,
                values.into_iter().map(|value| value.max(0) as u8).collect(),
            )
            .map(DynamicImage::ImageLuma8)
        }
        DecodingResult::I16(values) => clamped(values),
        DecodingResult::I32(values) => clamped(values),
        DecodingResult::I64(values) => clamped(values),
        DecodingResult::U32(values) => clamped(values),
        DecodingResult::U64(values) => clamped(values),
        _ => return None,
    };
    ImageBuffer::from_raw(width, height, levels).map(DynamicImage::ImageLuma16)
}
