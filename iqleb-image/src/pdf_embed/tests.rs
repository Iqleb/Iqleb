use std::io::Cursor;

use super::*;
use crate::fixtures::jpeg_with_exif_orientation;

fn encode(image: DynamicImage, format: image::ImageFormat) -> Vec<u8> {
    let mut bytes = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut bytes), format)
        .unwrap();
    bytes
}

fn photo() -> DynamicImage {
    DynamicImage::ImageRgb8(image::RgbImage::from_fn(6, 4, |x, y| {
        image::Rgb([x as u8 * 40, y as u8 * 60, 90])
    }))
}

fn with_comment(jpeg: &[u8]) -> Vec<u8> {
    let mut out = jpeg[..2].to_vec();
    out.extend([0xFF, 0xFE, 0, 7]);
    out.extend(b"GPS42");
    out.extend(&jpeg[2..]);
    out
}

fn written(dir: &Path, name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn frame_offset(jpeg: &[u8]) -> usize {
    jpeg.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap()
}

#[test]
fn a_baseline_jpeg_is_embeddable_with_its_stored_size_and_orientation() {
    let dir = tempfile::tempdir().unwrap();
    let rgb = encode(photo(), image::ImageFormat::Jpeg);
    let gray = encode(
        DynamicImage::ImageLuma8(photo().to_luma8()),
        image::ImageFormat::Jpeg,
    );
    let rotated = jpeg_with_exif_orientation(&rgb, 6);
    let stream = |name, bytes: &[u8]| jpeg_stream(&written(dir.path(), name, bytes)).unwrap();
    let expected = |orientation, end: usize| JpegStream {
        width: 6,
        height: 4,
        color: PdfColor::Rgb,
        orientation,
        camera_data: false,
        colour_transform: None,
        icc: None,
        profile_dropped: false,
        end: end as u64,
    };
    assert_eq!(stream("rgb.jpg", &rgb), Some(expected(1, rgb.len())));
    assert_eq!(stream("gray.jpg", &gray).unwrap().color, PdfColor::Gray);
    assert_eq!(
        stream("rotated.jpg", &rotated),
        Some(expected(6, rotated.len()))
    );
}

#[test]
fn the_embedded_orientation_matches_the_one_decoding_applies() {
    let dir = tempfile::tempdir().unwrap();
    let rgb = encode(photo(), image::ImageFormat::Jpeg);
    for orientation in 1..=8u16 {
        let path = written(
            dir.path(),
            "o.jpg",
            &jpeg_with_exif_orientation(&rgb, orientation),
        );
        let stream = jpeg_stream(&path).unwrap().unwrap();
        let mut stored = image::load_from_memory(&rgb).unwrap();
        stored.apply_orientation(
            image::metadata::Orientation::from_exif(stream.orientation).unwrap(),
        );
        let decoded = crate::decode_from_path(&path).unwrap();
        assert_eq!(
            decoded.inner().to_rgb8(),
            stored.to_rgb8(),
            "orientation {orientation}"
        );
    }
}

#[test]
fn frames_a_pdf_reader_cannot_take_verbatim_fall_back_to_pixels() {
    let dir = tempfile::tempdir().unwrap();
    let rgb = encode(photo(), image::ImageFormat::Jpeg);
    let at = frame_offset(&rgb);
    let mut arithmetic = rgb.clone();
    arithmetic[at + 1] = 0xC9;
    let mut twelve_bit = rgb.clone();
    twelve_bit[at + 4] = 12;
    for (name, bytes) in [
        ("arithmetic.jpg", arithmetic),
        ("twelve.jpg", twelve_bit),
        ("cut.jpg", rgb[..at].to_vec()),
        ("png.jpg", encode(photo(), image::ImageFormat::Png)),
    ] {
        assert_eq!(
            jpeg_stream(&written(dir.path(), name, &bytes)).unwrap(),
            None,
            "{name}"
        );
    }
}

#[test]
fn the_copied_stream_drops_exif_and_comments_and_keeps_every_sample() {
    let dir = tempfile::tempdir().unwrap();
    let rgb = encode(photo(), image::ImageFormat::Jpeg);
    let tagged = with_comment(&jpeg_with_exif_orientation(&rgb, 6));
    let mut copied = Vec::new();
    let path = written(dir.path(), "t.jpg", &tagged);
    let stream = jpeg_stream(&path).unwrap().unwrap();
    copy_jpeg_stream(&path, &stream, &mut copied).unwrap();
    assert!(!copied.windows(4).any(|w| w == b"Exif"));
    assert!(!copied.windows(5).any(|w| w == b"GPS42"));
    assert!(copied.windows(4).any(|w| w == b"JFIF"));
    assert_eq!(copied, rgb);
}

#[test]
fn the_copied_stream_ends_at_the_pictures_own_end_marker() {
    let dir = tempfile::tempdir().unwrap();
    let rgb = encode(photo(), image::ImageFormat::Jpeg);
    let mut two = rgb.clone();
    two.extend(jpeg_with_exif_orientation(&rgb, 6));
    let path = written(dir.path(), "two.jpg", &two);
    let stream = jpeg_stream(&path).unwrap().unwrap();
    let mut copied = Vec::new();
    copy_jpeg_stream(&path, &stream, &mut copied).unwrap();
    assert_eq!(copied, rgb);
}

fn with_profile(jpeg: &[u8], space: &[u8; 4]) -> Vec<u8> {
    let mut profile = vec![0u8; 132];
    profile[..4].copy_from_slice(&132u32.to_be_bytes());
    profile[36..40].copy_from_slice(b"acsp");
    profile[16..20].copy_from_slice(space);
    let mut data = b"ICC_PROFILE\0\x01\x01".to_vec();
    data.extend(&profile);
    let mut out = jpeg[..2].to_vec();
    out.extend([0xFF, 0xE2]);
    out.extend(((data.len() + 2) as u16).to_be_bytes());
    out.extend(data);
    out.extend(&jpeg[2..]);
    out
}

#[test]
fn a_jpeg_profile_travels_beside_the_stream_only_when_its_space_matches() {
    let dir = tempfile::tempdir().unwrap();
    let rgb = encode(photo(), image::ImageFormat::Jpeg);
    let stream = |name, space| {
        jpeg_stream(&written(dir.path(), name, &with_profile(&rgb, space)))
            .unwrap()
            .unwrap()
    };
    let kept = stream("kept.jpg", b"RGB ");
    assert_eq!(
        kept.icc.as_ref().map(|icc| &icc[16..20]),
        Some(&b"RGB "[..])
    );
    assert!(!kept.profile_dropped);
    let dropped = stream("dropped.jpg", b"CMYK");
    assert_eq!((dropped.icc, dropped.profile_dropped), (None, true));
    let mut copied = Vec::new();
    copy_jpeg_stream(&dir.path().join("kept.jpg"), &kept, &mut copied).unwrap();
    assert_eq!(copied, rgb);
}

fn samples(raster: &PdfRaster, alpha: bool) -> Vec<u8> {
    let mut out = Vec::new();
    if alpha {
        raster.write_alpha(&mut out, || false).unwrap();
    } else {
        raster.write_color(&mut out, || false).unwrap();
    }
    out
}

#[test]
fn eight_bit_layouts_keep_their_samples_and_split_alpha_only_when_used() {
    let opaque = DecodedImage::from_rgba8(2, 1, vec![1, 2, 3, 255, 4, 5, 6, 255]).unwrap();
    let raster = opaque.pdf_raster();
    assert_eq!(
        (raster.color(), raster.bits(), raster.has_alpha()),
        (PdfColor::Rgb, 8, false)
    );
    assert_eq!(samples(&raster, false), [1, 2, 3, 4, 5, 6]);

    let clear = DecodedImage::from_rgba8(2, 1, vec![1, 2, 3, 255, 4, 5, 6, 0]).unwrap();
    let raster = clear.pdf_raster();
    assert!(raster.has_alpha());
    assert_eq!(samples(&raster, true), [255, 0]);

    let gray = DecodedImage::from_dynamic(DynamicImage::ImageLumaA8(
        image::GrayAlphaImage::from_raw(2, 1, vec![7, 128, 9, 255]).unwrap(),
    ));
    let raster = gray.pdf_raster();
    assert_eq!((raster.color(), raster.has_alpha()), (PdfColor::Gray, true));
    assert_eq!(samples(&raster, false), [7, 9]);
    assert_eq!(samples(&raster, true), [128, 255]);
    assert!(!raster.reduced());
}

#[test]
fn sixteen_bit_samples_are_big_endian_and_any_alpha_below_full_counts() {
    let image = DecodedImage::from_dynamic(DynamicImage::ImageLumaA16(
        image::ImageBuffer::from_raw(1, 1, vec![0x1234u16, 0xFFFE]).unwrap(),
    ));
    let raster = image.pdf_raster();
    assert_eq!((raster.bits(), raster.has_alpha()), (16, true));
    assert_eq!(samples(&raster, false), [0x12, 0x34]);
    assert_eq!(samples(&raster, true), [0xFF, 0xFE]);
}

#[test]
fn floating_point_samples_reduce_to_sixteen_bits_with_nan_as_zero() {
    let image = DecodedImage::from_dynamic(DynamicImage::ImageRgb32F(
        image::ImageBuffer::from_raw(1, 1, vec![f32::NAN, 1.0, 2.0]).unwrap(),
    ));
    let raster = image.pdf_raster();
    assert!(raster.reduced());
    assert_eq!((raster.bits(), raster.has_alpha()), (16, false));
    assert_eq!(samples(&raster, false), [0, 0, 0xFF, 0xFF, 0xFF, 0xFF]);
}

#[test]
fn a_profile_travels_only_with_pixels_of_its_colour_space() {
    let profile = |space: &[u8; 4]| {
        let mut bytes = vec![0u8; 132];
        bytes[16..20].copy_from_slice(space);
        bytes
    };
    let rgb = DecodedImage::from_rgba8(1, 1, vec![1, 2, 3, 255]).unwrap();
    let tagged = rgb.clone().with_icc_profile(Some(profile(b"RGB ")));
    assert_eq!(
        tagged.pdf_raster().icc_profile(),
        Some(profile(b"RGB ").as_slice())
    );
    let mismatched = rgb.with_icc_profile(Some(profile(b"GRAY")));
    assert_eq!(mismatched.pdf_raster().icc_profile(), None);
}

#[test]
fn a_cancelled_write_stops_with_an_interrupted_error() {
    let image = DecodedImage::from_rgba8(1, 2, vec![0; 8]).unwrap();
    let error = image
        .pdf_raster()
        .write_color(&mut Vec::new(), || true)
        .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::Interrupted);
}
