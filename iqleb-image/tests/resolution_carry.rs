#[path = "support/animation_fixtures.rs"]
#[allow(dead_code)]
mod animation_fixtures;
#[path = "support/icc_fixtures.rs"]
#[allow(dead_code)]
mod icc_fixtures;

use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::codecs::jpeg::{JpegEncoder, PixelDensity, PixelDensityUnit};
use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder, RgbImage};
use iqleb_image::{decode_from_path, encode_to_path, read_resolution, DecodedImage, ImageOptions};
use tiff::encoder::{colortype, Rational, TiffEncoder};
use tiff::tags::{ResolutionUnit, Tag};

const STORING: [&str; 4] = ["png", "jpg", "tif", "bmp"];

fn pixels() -> RgbImage {
    RgbImage::from_fn(8, 4, |x, y| {
        image::Rgb([(x * 30) as u8, (y * 60) as u8, (x + y) as u8])
    })
}

fn plain_png(image: &RgbImage) -> Vec<u8> {
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes)
        .write_image(
            image.as_raw(),
            image.width(),
            image.height(),
            ExtendedColorType::Rgb8,
        )
        .unwrap();
    bytes
}

fn phys_chunk(x: u32, y: u32, unit: u8) -> Vec<u8> {
    let body = [&x.to_be_bytes()[..], &y.to_be_bytes(), &[unit]].concat();
    animation_fixtures::png_chunk(b"pHYs", &body)
}

fn png_with(path: &Path, x: u32, y: u32, unit: u8) {
    let mut bytes = plain_png(&pixels());
    bytes.splice(33..33, phys_chunk(x, y, unit));
    std::fs::write(path, bytes).unwrap();
}

fn jpeg_with(path: &Path, x: u16, y: u16, unit: PixelDensityUnit) {
    let image = pixels();
    let mut bytes = Vec::new();
    let mut encoder = JpegEncoder::new(&mut bytes);
    encoder.set_pixel_density(PixelDensity {
        density: (x, y),
        unit,
    });
    encoder
        .write_image(
            image.as_raw(),
            image.width(),
            image.height(),
            ExtendedColorType::Rgb8,
        )
        .unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn tiff_with(path: &Path, x: u32, y: u32, unit: ResolutionUnit) {
    let image = pixels();
    let mut encoder = TiffEncoder::new(std::fs::File::create(path).unwrap()).unwrap();
    let mut page = encoder
        .new_image::<colortype::RGB8>(image.width(), image.height())
        .unwrap();
    page.resolution(unit, Rational { n: x, d: 1 });
    page.encoder()
        .write_tag(Tag::YResolution, Rational { n: y, d: 1 })
        .unwrap();
    page.write_data(image.as_raw()).unwrap();
}

fn bmp_with(path: &Path, x: i32, y: i32) {
    let image = pixels();
    let mut bytes = Vec::new();
    image::DynamicImage::ImageRgb8(image)
        .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Bmp)
        .unwrap();
    bytes[38..42].copy_from_slice(&x.to_le_bytes());
    bytes[42..46].copy_from_slice(&y.to_le_bytes());
    std::fs::write(path, bytes).unwrap();
}

fn ppm(dpi: f64) -> u32 {
    (dpi * 39.370_078_740_157_48).round() as u32
}

fn source(dir: &Path, extension: &str, x: u16, y: u16) -> PathBuf {
    let path = dir.join(format!("source.{extension}"));
    match extension {
        "png" => png_with(&path, ppm(f64::from(x)), ppm(f64::from(y)), 1),
        "jpg" => jpeg_with(&path, x, y, PixelDensityUnit::Inches),
        "tif" => tiff_with(&path, u32::from(x), u32::from(y), ResolutionUnit::Inch),
        _ => bmp_with(&path, ppm(f64::from(x)) as i32, ppm(f64::from(y)) as i32),
    }
    path
}

fn convert(input: &Path, dir: &Path, extension: &str) -> PathBuf {
    let output = dir.join(format!("out.{extension}"));
    let image = decode_from_path(input).unwrap();
    encode_to_path(&output, &image, ImageOptions::default()).unwrap();
    output
}

fn assert_dpi(path: &Path, x: f64, y: f64) {
    let found = read_resolution(path, 0).unwrap_or_else(|| panic!("{path:?} has no resolution"));
    assert!(
        (found.x - x).abs() < 0.02 && (found.y - y).abs() < 0.02,
        "{path:?}: {found:?} != {x}x{y}"
    );
}

fn carries(x: u16, y: u16) {
    for from in STORING {
        for to in STORING {
            let dir = tempfile::tempdir().unwrap();
            let input = source(dir.path(), from, x, y);
            assert_dpi(&input, f64::from(x), f64::from(y));
            let output = convert(&input, dir.path(), to);
            assert_dpi(&output, f64::from(x), f64::from(y));
        }
    }
}

#[test]
fn a_300_dpi_source_keeps_300_dpi_in_every_target_that_can_store_it() {
    carries(300, 300);
}

#[test]
fn a_72_dpi_source_keeps_72_dpi_in_every_target_that_can_store_it() {
    carries(72, 72);
}

#[test]
fn non_square_densities_keep_each_axis() {
    carries(300, 600);
}

#[test]
fn webp_and_gif_targets_carry_no_resolution() {
    for from in STORING {
        for to in ["webp", "gif"] {
            let dir = tempfile::tempdir().unwrap();
            let input = source(dir.path(), from, 300, 300);
            let output = convert(&input, dir.path(), to);
            assert_eq!(read_resolution(&output, 0), None, "{from} -> {to}");
        }
    }
}

#[test]
fn centimetre_and_metre_units_convert_to_dots_per_inch() {
    let dir = tempfile::tempdir().unwrap();
    let jpeg = dir.path().join("cm.jpg");
    jpeg_with(&jpeg, 118, 236, PixelDensityUnit::Centimeters);
    let png = dir.path().join("m.png");
    png_with(&png, 11_800, 23_600, 1);
    let tiff = dir.path().join("cm.tif");
    tiff_with(&tiff, 118, 236, ResolutionUnit::Centimeter);
    for input in [jpeg, png, tiff] {
        let output = convert(&input, dir.path(), "bmp");
        assert_dpi(&output, 299.72, 599.44);
    }
}

#[test]
fn aspect_ratio_only_and_unitless_sources_carry_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let jpeg = dir.path().join("a.jpg");
    jpeg_with(&jpeg, 1, 1, PixelDensityUnit::PixelAspectRatio);
    let png = dir.path().join("a.png");
    png_with(&png, 11_811, 11_811, 0);
    let tiff = dir.path().join("a.tif");
    tiff_with(&tiff, 72, 72, ResolutionUnit::None);
    for input in [jpeg, png, tiff] {
        for to in STORING {
            assert_eq!(read_resolution(&convert(&input, dir.path(), to), 0), None);
        }
    }
}

#[test]
fn unrepresentable_densities_are_dropped_not_garbled() {
    let dir = tempfile::tempdir().unwrap();
    let huge = dir.path().join("huge.png");
    png_with(&huge, u32::MAX, u32::MAX, 1);
    let tiny = dir.path().join("tiny.png");
    png_with(&tiny, 1, 1, 1);
    let lopsided = dir.path().join("lopsided.png");
    png_with(&lopsided, 11_811, u32::MAX, 1);
    for input in [huge, tiny, lopsided] {
        for to in STORING {
            assert_eq!(
                read_resolution(&convert(&input, dir.path(), to), 0),
                None,
                "{to}"
            );
        }
    }
}

#[test]
fn a_size_limited_jpeg_keeps_the_resolution() {
    let dir = tempfile::tempdir().unwrap();
    let input = source(dir.path(), "png", 300, 150);
    let output = dir.path().join("out.jpg");
    let options = ImageOptions::default().with_max_bytes(Some(4_000)).unwrap();
    encode_to_path(&output, &decode_from_path(&input).unwrap(), options).unwrap();
    assert_dpi(&output, 300.0, 150.0);
}

#[test]
fn a_tiff_page_with_orientation_swaps_the_axes() {
    let dir = tempfile::tempdir().unwrap();
    for (orientation, swapped) in [
        (1u16, false),
        (3, false),
        (5, true),
        (6, true),
        (7, true),
        (8, true),
    ] {
        let path = dir.path().join("o.tif");
        let image = pixels();
        let mut encoder = TiffEncoder::new(std::fs::File::create(&path).unwrap()).unwrap();
        let mut page = encoder
            .new_image::<colortype::RGB8>(image.width(), image.height())
            .unwrap();
        page.resolution(ResolutionUnit::Inch, Rational { n: 300, d: 1 });
        page.encoder()
            .write_tag(Tag::YResolution, Rational { n: 600, d: 1 })
            .unwrap();
        page.encoder()
            .write_tag(Tag::Orientation, orientation)
            .unwrap();
        page.write_data(image.as_raw()).unwrap();
        let output = convert(&path, dir.path(), "png");
        let (x, y) = if swapped {
            (600.0, 300.0)
        } else {
            (300.0, 600.0)
        };
        assert_dpi(&output, x, y);
    }
}

#[test]
fn a_multi_page_tiff_gives_each_page_its_own_resolution() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pages.tif");
    let image = pixels();
    let mut encoder = TiffEncoder::new(std::fs::File::create(&path).unwrap()).unwrap();
    for dpi in [300, 100] {
        let mut page = encoder
            .new_image::<colortype::RGB8>(image.width(), image.height())
            .unwrap();
        page.resolution(ResolutionUnit::Inch, Rational { n: dpi, d: 1 });
        page.write_data(image.as_raw()).unwrap();
    }
    assert_dpi(&convert(&path, dir.path(), "png"), 300.0, 300.0);
    let second = dir.path().join("second.png");
    let page = iqleb_image::decode_frame(&path, 1).unwrap();
    encode_to_path(&second, &page, ImageOptions::default()).unwrap();
    assert_dpi(&second, 100.0, 100.0);
}

#[test]
fn decoded_images_built_from_pixels_carry_no_resolution() {
    let image = DecodedImage::from_rgba8(1, 1, vec![0; 4]).unwrap();
    let dir = tempfile::tempdir().unwrap();
    for to in STORING {
        let path = dir.path().join(format!("o.{to}"));
        encode_to_path(&path, &image, ImageOptions::default()).unwrap();
        assert_eq!(read_resolution(&path, 0), None, "{to}");
    }
}

#[test]
fn every_frame_of_an_animated_png_carries_the_png_resolution() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("animated.png");
    let mut bytes = animation_fixtures::apng();
    bytes.splice(33..33, phys_chunk(11_811, 23_622, 1));
    std::fs::write(&path, bytes).unwrap();
    let mut seen = 0;
    iqleb_image::decode_frames(&path, |frame| {
        let out = dir.path().join(format!("frame{seen}.bmp"));
        encode_to_path(&out, &frame.unwrap(), ImageOptions::default()).unwrap();
        assert_dpi(&out, 300.0, 600.0);
        seen += 1;
        true
    })
    .unwrap();
    assert_eq!(seen, 3);
    let last = iqleb_image::decode_frame(&path, 2).unwrap();
    let out = dir.path().join("last.jpg");
    encode_to_path(&out, &last, ImageOptions::default()).unwrap();
    assert_dpi(&out, 300.0, 600.0);
}

#[test]
fn a_jpeg_with_exif_orientation_swaps_the_axes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rotated.jpg");
    jpeg_with(&path, 300, 600, PixelDensityUnit::Inches);
    let rotated = icc_fixtures::with_exif(&std::fs::read(&path).unwrap());
    std::fs::write(&path, rotated).unwrap();
    let image = decode_from_path(&path).unwrap();
    assert_eq!((image.width(), image.height()), (4, 8));
    assert_dpi(&convert(&path, dir.path(), "png"), 600.0, 300.0);
}

#[test]
fn a_thumbnail_keeps_the_resolution() {
    let dir = tempfile::tempdir().unwrap();
    let input = source(dir.path(), "png", 300, 150);
    let thumbnail = decode_from_path(&input).unwrap().thumbnail(4);
    assert_eq!(thumbnail.width(), 4);
    let out = dir.path().join("thumb.png");
    encode_to_path(&out, &thumbnail, ImageOptions::default()).unwrap();
    assert_dpi(&out, 300.0, 150.0);
}

#[test]
fn a_bmp_written_after_a_prefix_is_patched_in_place_and_leaves_the_cursor_at_the_end() {
    let dir = tempfile::tempdir().unwrap();
    let input = source(dir.path(), "tif", 300, 150);
    let image = decode_from_path(&input).unwrap();
    let mut cursor = Cursor::new(b"prefix".to_vec());
    cursor.set_position(6);
    iqleb_image::encode(
        iqleb_image::EncodeFormat::Bmp,
        &image,
        ImageOptions::default(),
        &mut cursor,
    )
    .unwrap();
    let bytes = cursor.get_ref().clone();
    assert_eq!(cursor.position() as usize, bytes.len());
    assert_eq!(&bytes[..6], b"prefix");
    let path = dir.path().join("prefixed.bmp");
    std::fs::write(&path, &bytes[6..]).unwrap();
    assert_dpi(&path, 300.0, 150.0);
    let plain = dir.path().join("plain.bmp");
    encode_to_path(&plain, &image, ImageOptions::default()).unwrap();
    assert_eq!(std::fs::read(&plain).unwrap(), bytes[6..]);
}

#[test]
fn a_png_target_keeps_the_phys_chunk_between_ihdr_and_the_data_and_stays_valid() {
    let dir = tempfile::tempdir().unwrap();
    let input = source(dir.path(), "jpg", 300, 150);
    let output = convert(&input, dir.path(), "png");
    let bytes = std::fs::read(&output).unwrap();
    assert_eq!(&bytes[33..37], &[0, 0, 0, 9]);
    assert_eq!(&bytes[37..41], b"pHYs");
    assert_eq!(&bytes[41..45], &11_811u32.to_be_bytes());
    assert_eq!(&bytes[45..49], &5_906u32.to_be_bytes());
    assert_eq!(bytes[49], 1);
    assert_eq!(
        &bytes[50..54],
        &animation_fixtures::crc32(&bytes[37..50]).to_be_bytes()
    );
    assert_eq!(bytes.windows(4).filter(|w| w == b"pHYs").count(), 1);
    assert_eq!(decode_from_path(&output).unwrap().to_rgba8().0, 8);
}

#[test]
fn the_largest_storable_density_is_carried_and_one_dpi_more_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    for to in STORING {
        let at_limit = dir.path().join("limit.tif");
        tiff_with(&at_limit, 65_535, 65_535, ResolutionUnit::Inch);
        assert_dpi(&convert(&at_limit, dir.path(), to), 65_535.0, 65_535.0);
        let beyond = dir.path().join("beyond.tif");
        tiff_with(&beyond, 65_536, 65_535, ResolutionUnit::Inch);
        assert_eq!(
            read_resolution(&convert(&beyond, dir.path(), to), 0),
            None,
            "{to}"
        );
    }
}

#[test]
fn a_tiff_without_a_resolution_unit_is_read_as_inches() {
    let entries: [(u16, u16, u32); 11] = [
        (256, 4, 1),
        (257, 4, 1),
        (258, 3, 8),
        (259, 3, 1),
        (262, 3, 1),
        (273, 4, 146),
        (277, 3, 1),
        (278, 4, 1),
        (279, 4, 1),
        (282, 5, 148),
        (283, 5, 156),
    ];
    let mut bytes = b"II*\0\x08\0\0\0".to_vec();
    bytes.extend_from_slice(&11u16.to_le_bytes());
    for (tag, kind, value) in entries {
        bytes.extend_from_slice(&tag.to_le_bytes());
        bytes.extend_from_slice(&kind.to_le_bytes());
        bytes.extend_from_slice(&1u32.to_le_bytes());
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&[0, 0, 0, 0, 7, 0]);
    for _ in 0..2 {
        bytes.extend_from_slice(&300u32.to_le_bytes());
        bytes.extend_from_slice(&1u32.to_le_bytes());
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("unitless.tif");
    std::fs::write(&path, bytes).unwrap();
    assert_dpi(&path, 300.0, 300.0);
    assert_dpi(&convert(&path, dir.path(), "png"), 300.0, 300.0);
}

#[test]
fn densities_are_rounded_to_the_nearest_unit_the_target_stores() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("odd.png");
    png_with(&input, 11_002, 2_835, 1);
    let tiff = convert(&input, dir.path(), "tif");
    let found = read_resolution(&tiff, 0).unwrap();
    assert!(
        (found.x - 279.451).abs() < 1e-9 && (found.y - 72.009).abs() < 1e-9,
        "{found:?}"
    );
    let source = source(dir.path(), "tif", 72, 72);
    let bmp = std::fs::read(convert(&source, dir.path(), "bmp")).unwrap();
    assert_eq!(&bmp[38..42], &2_835i32.to_le_bytes());
    let png = std::fs::read(convert(&source, dir.path(), "png")).unwrap();
    assert_eq!(&png[41..45], &2_835u32.to_be_bytes());
}

#[test]
fn every_frame_of_a_sixteen_bit_animated_png_carries_the_png_resolution() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wide.png");
    let mut bytes = animation_fixtures::apng_wide(
        3,
        2,
        6,
        &[
            ([0, 0, 3, 2], 0, 0, [1000, 2000, 3000, 65535]),
            ([0, 0, 3, 2], 0, 0, [4000, 5000, 6000, 65535]),
        ],
    );
    bytes.splice(33..33, phys_chunk(11_811, 5_906, 1));
    std::fs::write(&path, bytes).unwrap();
    let mut seen = 0;
    iqleb_image::decode_frames(&path, |frame| {
        let out = dir.path().join(format!("wide{seen}.tif"));
        encode_to_path(&out, &frame.unwrap(), ImageOptions::default()).unwrap();
        assert_dpi(&out, 300.0, 150.0);
        seen += 1;
        true
    })
    .unwrap();
    assert_eq!(seen, 2);
}
