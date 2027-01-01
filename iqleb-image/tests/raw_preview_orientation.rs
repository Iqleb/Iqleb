#[path = "support/icc_fixtures.rs"]
#[allow(dead_code)]
mod icc_fixtures;
#[path = "support/raw_builder.rs"]
#[allow(dead_code)]
mod raw_builder;

use image::metadata::Orientation;
use iqleb_image::{decode_from_memory, decode_from_path, read_header_from_path, DecodedImage};
use raw_builder::{exif, jpeg, with_segment, write, Raw};

fn decode(raw: &Raw) -> DecodedImage {
    let dir = tempfile::tempdir().unwrap();
    decode_from_path(&write(&dir, "photo.nef", &raw.bytes())).unwrap()
}

fn turned(preview: &[u8], orientation: u8) -> (u32, u32, Vec<u8>) {
    let (width, height, pixels) = decode_from_memory(preview).unwrap().to_rgba8();
    let mut image =
        image::DynamicImage::ImageRgba8(image::RgbaImage::from_raw(width, height, pixels).unwrap());
    image.apply_orientation(Orientation::from_exif(orientation).unwrap());
    let rgba = image.to_rgba8();
    (rgba.width(), rgba.height(), rgba.into_raw())
}

fn raw(preview: Vec<u8>, orientation: Option<u16>) -> Raw {
    Raw {
        orientation,
        sensor: Some((64, 48)),
        ..Raw::new(vec![preview])
    }
}

#[test]
fn the_container_orientation_turns_a_preview_that_has_none_of_its_own() {
    let preview = jpeg(64, 48, 3);
    for orientation in 1..=8u16 {
        let image = decode(&raw(preview.clone(), Some(orientation)));
        let (width, height, pixels) = turned(&preview, orientation as u8);
        assert_eq!(
            (image.width(), image.height()),
            (width, height),
            "{orientation}"
        );
        assert_eq!(image.to_rgba8().2, pixels, "{orientation}");
    }
}

#[test]
fn a_container_without_an_orientation_tag_leaves_the_preview_upright() {
    let preview = jpeg(64, 48, 3);
    assert_eq!(
        decode(&raw(preview.clone(), None)).to_rgba8(),
        decode_from_memory(&preview).unwrap().to_rgba8()
    );
}

#[test]
fn an_orientation_inside_the_preview_wins_over_the_container() {
    let preview = with_segment(&jpeg(64, 48, 3), &exif(Some(3), None, None));
    let image = decode(&raw(preview.clone(), Some(6)));
    assert_eq!(
        image.to_rgba8(),
        decode_from_memory(&preview).unwrap().to_rgba8()
    );
    assert_eq!((image.width(), image.height()), (64, 48));
}

#[test]
fn a_preview_orientation_of_one_defers_to_the_container() {
    let preview = with_segment(&jpeg(64, 48, 3), &exif(Some(1), None, None));
    let image = decode(&raw(preview.clone(), Some(6)));
    assert_eq!((image.width(), image.height()), (48, 64));
}

#[test]
fn the_header_marks_a_turned_preview_as_reoriented_and_keeps_the_stored_size() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(&dir, "photo.nef", &raw(jpeg(64, 48, 3), Some(6)).bytes());
    let header = read_header_from_path(&path).unwrap();
    assert_eq!(
        (header.width, header.height, header.reoriented),
        (64, 48, true)
    );
}

#[test]
fn an_out_of_range_orientation_value_is_ignored() {
    let preview = jpeg(64, 48, 3);
    for value in [0u16, 9, 300] {
        assert_eq!(
            decode(&raw(preview.clone(), Some(value))).width(),
            64,
            "{value}"
        );
    }
}

fn untagged(preview: Vec<u8>) -> bool {
    decode(&raw(preview, None))
        .raw_preview()
        .unwrap()
        .untagged_colour()
}

#[test]
fn an_uncalibrated_colour_space_without_a_profile_is_reported_as_untagged() {
    assert!(untagged(with_segment(
        &jpeg(64, 48, 1),
        &exif(None, Some(65535), None)
    )));
}

#[test]
fn an_adobe_rgb_interoperability_index_without_a_profile_is_reported_as_untagged() {
    assert!(untagged(with_segment(
        &jpeg(64, 48, 1),
        &exif(None, Some(1), Some("R03"))
    )));
}

#[test]
fn declared_srgb_and_the_srgb_interoperability_index_are_not_untagged() {
    assert!(!untagged(with_segment(
        &jpeg(64, 48, 1),
        &exif(None, Some(1), Some("R98"))
    )));
    assert!(!untagged(with_segment(
        &jpeg(64, 48, 1),
        &exif(None, Some(1), None)
    )));
    assert!(!untagged(jpeg(64, 48, 1)));
}

#[test]
fn a_profile_makes_an_uncalibrated_preview_tagged_and_is_carried() {
    let profile = icc_fixtures::rgb_profile();
    let preview = with_segment(
        &icc_fixtures::tagged_jpeg(&profile),
        &exif(None, Some(65535), None),
    );
    let image = decode(&Raw {
        sensor: Some((16, 16)),
        ..Raw::new(vec![preview])
    });
    assert!(!image.raw_preview().unwrap().untagged_colour());
    assert_eq!(image.icc_profile(), Some(profile.as_slice()));
}

#[test]
fn the_pixels_of_an_untagged_preview_are_carried_unchanged() {
    let preview = with_segment(&jpeg(64, 48, 1), &exif(None, Some(65535), None));
    let image = decode(&raw(preview.clone(), None));
    assert_eq!(
        image.to_rgba8(),
        decode_from_memory(&preview).unwrap().to_rgba8()
    );
    assert!(image.icc_profile().is_none());
}
