use super::support::file;
use std::io::Cursor;
use std::path::Path;

use image::{DynamicImage, ImageFormat};
use iqleb_core::{
    convert, inspect, ConvertOptions, ImageInspection, InputFormat, OutputFormat, SheetSelector,
};

fn encoded(image: DynamicImage, format: ImageFormat) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    image.write_to(&mut bytes, format).expect("encode");
    bytes.into_inner()
}

fn rgb(width: u32, height: u32) -> DynamicImage {
    DynamicImage::ImageRgb8(image::RgbImage::from_fn(width, height, |x, y| {
        image::Rgb([(x as u8).wrapping_mul(30), (y as u8).wrapping_mul(30), 7])
    }))
}

fn rgba(width: u32, height: u32) -> DynamicImage {
    DynamicImage::ImageRgba8(image::RgbaImage::from_fn(width, height, |x, y| {
        image::Rgba([
            (x as u8).wrapping_mul(30),
            (y as u8).wrapping_mul(30),
            7,
            90,
        ])
    }))
}

fn described(input: &Path, frame: Option<usize>) -> (InputFormat, ImageInspection) {
    let selector = frame.map(SheetSelector::Index);
    let info = inspect(input, selector.as_ref()).expect("inspect");
    (info.format, info.image.expect("image"))
}

fn assert_frame_parity(input: &Path, frame: Option<usize>) -> ImageInspection {
    let (format, reported) = described(input, frame);
    let to = if format == InputFormat::Png {
        OutputFormat::Tiff
    } else {
        OutputFormat::Png
    };
    let dir = tempfile::tempdir().expect("temp dir");
    let output = dir.path().join(format!("out.{}", to.extension()));
    let options = ConvertOptions {
        to,
        sheet: frame.map(SheetSelector::Index),
        ..Default::default()
    };
    convert(input, &output, &options, |_| {}).expect("convert");
    let (_, written) = described(&output, None);
    assert_eq!(
        (written.width, written.height, written.frames),
        (reported.width, reported.height, 1),
        "written size"
    );
    let expected = match (to, reported.color_type.as_str()) {
        (OutputFormat::Tiff, "LA8") => "RGBA8",
        (_, kept) => kept,
    };
    assert_eq!(written.color_type, expected, "colour type");
    let decoded = image::open(&output).expect("decode output");
    assert_eq!(
        (decoded.width(), decoded.height()),
        (reported.width, reported.height)
    );
    reported
}

fn check_still(name: &str, bytes: &[u8], format: InputFormat, width: u32, height: u32) {
    let (_dir, input) = file(name, bytes);
    assert_eq!(described(&input, None).0, format);
    let reported = assert_frame_parity(&input, None);
    assert_eq!(
        (reported.width, reported.height, reported.frames),
        (width, height, 1)
    );
}

#[test]
fn png_colour_types() {
    let images = [
        rgb(5, 3),
        rgba(5, 3),
        DynamicImage::ImageLuma8(rgb(5, 3).to_luma8()),
        DynamicImage::ImageLumaA8(rgba(5, 3).to_luma_alpha8()),
        DynamicImage::ImageRgb16(rgb(5, 3).to_rgb16()),
    ];
    for image in images {
        check_still(
            "a.png",
            &encoded(image, ImageFormat::Png),
            InputFormat::Png,
            5,
            3,
        );
    }
}

#[test]
fn jpeg_bmp_webp_tga_still_pictures() {
    for (name, format, kind, image) in [
        ("a.jpg", ImageFormat::Jpeg, InputFormat::Jpeg, rgb(9, 4)),
        ("a.bmp", ImageFormat::Bmp, InputFormat::Bmp, rgb(9, 4)),
        ("a.bmp", ImageFormat::Bmp, InputFormat::Bmp, rgba(9, 4)),
        ("a.webp", ImageFormat::WebP, InputFormat::Webp, rgb(9, 4)),
        ("a.webp", ImageFormat::WebP, InputFormat::Webp, rgba(9, 4)),
        ("a.tga", ImageFormat::Tga, InputFormat::Tga, rgba(9, 4)),
        ("a.tif", ImageFormat::Tiff, InputFormat::Tiff, rgba(9, 4)),
    ] {
        check_still(name, &encoded(image, format), kind, 9, 4);
    }
}

#[test]
fn pam_with_alpha() {
    let mut bytes =
        b"P7\nWIDTH 3\nHEIGHT 2\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n".to_vec();
    bytes.extend([10u8, 20, 30, 40].repeat(6));
    check_still("a.pam", &bytes, InputFormat::Pnm, 3, 2);
}

#[test]
fn qoi_with_and_without_alpha() {
    for channels in [3u8, 4] {
        let mut bytes = b"qoif".to_vec();
        bytes.extend(3u32.to_be_bytes());
        bytes.extend(2u32.to_be_bytes());
        bytes.extend([channels, 0]);
        for pixel in 0..6u8 {
            bytes.extend([0xfe, pixel * 40, 1, 2]);
        }
        bytes.extend([0, 0, 0, 0, 0, 0, 0, 1]);
        check_still("a.qoi", &bytes, InputFormat::Qoi, 3, 2);
    }
}

#[test]
fn svg_reports_the_size_it_draws() {
    check_still(
        "a.svg",
        br##"<svg xmlns="http://www.w3.org/2000/svg" width="31" height="17" viewBox="0 0 62 34"><rect width="10" height="10" fill="#f00"/></svg>"##,
        InputFormat::Svg,
        31,
        17,
    );
}

fn check_frames(input: &Path, sizes: &[(u32, u32)]) {
    let first = assert_frame_parity(input, None);
    assert_eq!(first.frames, sizes.len());
    assert_eq!((first.width, first.height), sizes[0]);
    for (index, size) in sizes.iter().enumerate() {
        let reported = assert_frame_parity(input, Some(index));
        assert_eq!(reported.frames, sizes.len());
        assert_eq!((reported.width, reported.height), *size, "frame {index}");
    }
}

#[test]
fn animated_gif_frame_count() {
    let mut bytes = Vec::new();
    {
        let mut encoder = image::codecs::gif::GifEncoder::new(&mut bytes);
        for shade in [0u8, 120, 240] {
            let frame = image::RgbaImage::from_pixel(6, 5, image::Rgba([shade, 0, 0, 255]));
            encoder
                .encode_frame(image::Frame::new(frame))
                .expect("frame");
        }
    }
    let (_dir, input) = file("a.gif", &bytes);
    assert_eq!(described(&input, None).0, InputFormat::Gif);
    check_frames(&input, &[(6, 5); 3]);
}

fn multi_page_tiff(sizes: &[(u32, u32)]) -> Vec<u8> {
    let mut bytes = b"II*\0".to_vec();
    let mut link = bytes.len();
    bytes.extend([0u8; 4]);
    for &(width, height) in sizes {
        let strip = bytes.len() as u32;
        bytes.extend(vec![128u8; (width * height) as usize]);
        if bytes.len() % 2 == 1 {
            bytes.push(0);
        }
        let directory = bytes.len() as u32;
        bytes[link..link + 4].copy_from_slice(&directory.to_le_bytes());
        let entries = [
            (256u16, width),
            (257, height),
            (258, 8),
            (259, 1),
            (262, 1),
            (273, strip),
            (277, 1),
            (278, height),
            (279, width * height),
        ];
        bytes.extend((entries.len() as u16).to_le_bytes());
        for (tag, value) in entries {
            bytes.extend(tag.to_le_bytes());
            bytes.extend(4u16.to_le_bytes());
            bytes.extend(1u32.to_le_bytes());
            bytes.extend(value.to_le_bytes());
        }
        link = bytes.len();
        bytes.extend([0u8; 4]);
    }
    bytes
}

#[test]
fn multi_page_tiff_reports_each_page_size() {
    let sizes = [(4, 3), (7, 2), (5, 5)];
    let (_dir, input) = file("a.tiff", &multi_page_tiff(&sizes));
    check_frames(&input, &sizes);
}

fn icon(sides: &[u32]) -> Vec<u8> {
    let pictures: Vec<Vec<u8>> = sides
        .iter()
        .map(|&side| encoded(rgba(side, side), ImageFormat::Png))
        .collect();
    let mut bytes = vec![0, 0, 1, 0];
    bytes.extend((sides.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sides.len() as u32;
    for (&side, picture) in sides.iter().zip(&pictures) {
        bytes.extend([side as u8, side as u8, 0, 0, 1, 0, 32, 0]);
        bytes.extend((picture.len() as u32).to_le_bytes());
        bytes.extend(offset.to_le_bytes());
        offset += picture.len() as u32;
    }
    bytes.extend(pictures.concat());
    bytes
}

#[test]
fn ico_reports_every_embedded_size() {
    let (_dir, input) = file("a.ico", &icon(&[32, 16, 48]));
    let reported: Vec<(u32, u32)> = (0..3)
        .map(|index| {
            let (format, image) = described(&input, Some(index));
            assert_eq!(format, InputFormat::Ico);
            (image.width, image.height)
        })
        .collect();
    let mut sorted = reported.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, [(16, 16), (32, 32), (48, 48)]);
    check_frames(&input, &reported);
}
