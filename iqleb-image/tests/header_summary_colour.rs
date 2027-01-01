use image::{DynamicImage, ImageBuffer};
use iqleb_image::{read_summary_from_path, ColorType, ImageError};

fn summary_of(name: &str, image: DynamicImage) -> (u32, u32, ColorType) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    image.save(&path).unwrap();
    let summary = read_summary_from_path(&path, None).unwrap();
    (summary.width, summary.height, summary.color_type)
}

#[test]
fn the_header_reports_size_and_colour_without_decoding_each_format() {
    let rgb8 = || DynamicImage::ImageRgb8(ImageBuffer::from_pixel(5, 3, image::Rgb([1, 2, 3])));
    let rgba16 =
        DynamicImage::ImageRgba16(ImageBuffer::from_pixel(4, 2, image::Rgba([1, 2, 3, 4])));
    let luma8 = DynamicImage::ImageLuma8(ImageBuffer::from_pixel(6, 7, image::Luma([9])));
    assert_eq!(summary_of("a.png", rgba16), (4, 2, ColorType::Rgba16));
    assert_eq!(summary_of("a.png", luma8), (6, 7, ColorType::L8));
    assert_eq!(summary_of("a.jpg", rgb8()), (5, 3, ColorType::Rgb8));
    assert_eq!(summary_of("a.bmp", rgb8()), (5, 3, ColorType::Rgb8));
    assert_eq!(summary_of("a.gif", rgb8()), (5, 3, ColorType::Rgba8));
}

#[test]
fn a_later_frame_of_a_single_image_format_is_out_of_range() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.png");
    DynamicImage::ImageLuma8(ImageBuffer::from_pixel(2, 2, image::Luma([0])))
        .save(&path)
        .unwrap();
    assert!(matches!(
        read_summary_from_path(&path, Some(1)),
        Err(ImageError::FrameOutOfRange {
            index: 1,
            count: 1,
            ..
        })
    ));
    assert!(read_summary_from_path(&path, Some(0)).is_ok());
}
