use image::{DynamicImage, ImageBuffer};

pub fn patterns16() -> [DynamicImage; 4] {
    let values = [0u16, 1, 2, 255, 256, 257, 258, 1023, 1024, 65534, 65535];
    let width = values.len() as u32;
    [
        DynamicImage::ImageLuma16(ImageBuffer::from_raw(width, 1, values.to_vec()).unwrap()),
        DynamicImage::ImageLumaA16(
            ImageBuffer::from_raw(
                width,
                1,
                values.iter().flat_map(|&v| [v, 65535 - v]).collect(),
            )
            .unwrap(),
        ),
        DynamicImage::ImageRgb16(
            ImageBuffer::from_raw(
                width,
                1,
                values.iter().flat_map(|&v| [v, 65535 - v, v / 2]).collect(),
            )
            .unwrap(),
        ),
        DynamicImage::ImageRgba16(
            ImageBuffer::from_raw(
                width,
                1,
                values
                    .iter()
                    .flat_map(|&v| [v, 65535 - v, v / 2, v])
                    .collect(),
            )
            .unwrap(),
        ),
    ]
}
