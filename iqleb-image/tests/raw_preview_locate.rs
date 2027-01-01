#[path = "support/raw_builder.rs"]
#[allow(dead_code)]
mod raw_builder;

use iqleb_image::{decode_from_memory, decode_from_path, read_header_from_path, DecodedImage};
use raw_builder::{jpeg, write, Raw, Tiff};

fn decode(raw: &Raw, name: &str) -> DecodedImage {
    let dir = tempfile::tempdir().unwrap();
    decode_from_path(&write(&dir, name, &raw.bytes())).unwrap()
}

fn full(preview: Vec<u8>, sensor: (u32, u32)) -> Raw {
    Raw {
        sensor: Some(sensor),
        ..Raw::new(vec![preview])
    }
}

#[test]
fn the_preview_decodes_to_exactly_the_pixels_of_its_own_jpeg() {
    let preview = jpeg(64, 48, 7);
    let image = decode(&full(preview.clone(), (64, 48)), "photo.dng");
    let expected = decode_from_memory(&preview).unwrap();
    assert_eq!((image.width(), image.height()), (64, 48));
    assert_eq!(image.to_rgba8(), expected.to_rgba8());
    assert!(image.raw_preview().is_some());
}

#[test]
fn the_largest_embedded_preview_wins_over_smaller_ones_in_any_order() {
    let preview = jpeg(80, 60, 1);
    for previews in [
        vec![jpeg(16, 12, 2), preview.clone(), jpeg(40, 30, 3)],
        vec![preview.clone(), jpeg(16, 12, 2)],
        vec![jpeg(16, 12, 2), jpeg(40, 30, 3), preview.clone()],
    ] {
        let raw = Raw {
            sensor: Some((80, 60)),
            ..Raw::new(previews)
        };
        let image = decode(&raw, "photo.nef");
        assert_eq!(
            image.to_rgba8(),
            decode_from_memory(&preview).unwrap().to_rgba8()
        );
    }
}

#[test]
fn a_big_endian_container_is_read() {
    let raw = Raw {
        big: true,
        ..full(jpeg(32, 24, 4), (32, 24))
    };
    assert_eq!(decode(&raw, "photo.nrw").width(), 32);
}

#[test]
fn every_registered_extension_reads_a_tiff_family_container_in_any_case() {
    for name in ["a.dng", "a.CR2", "a.Nef", "a.nrw", "a.PEF", "a.srw"] {
        assert_eq!(
            decode(&full(jpeg(16, 16, 1), (16, 16)), name).height(),
            16,
            "{name}"
        );
    }
}

#[test]
fn the_recorded_picture_size_is_exif_then_crop_then_active_area_then_the_sensor() {
    let preview = jpeg(100, 80, 1);
    let cases = [
        Raw {
            exif_size: Some((100, 80)),
            crop: Some((4000, 3000)),
            active_area: Some([0, 0, 3000, 4000]),
            sensor: Some((5000, 4000)),
            ..Raw::new(vec![preview.clone()])
        },
        Raw {
            crop: Some((100, 80)),
            active_area: Some([0, 0, 3000, 4000]),
            sensor: Some((5000, 4000)),
            ..Raw::new(vec![preview.clone()])
        },
        Raw {
            active_area: Some([2, 4, 82, 104]),
            sensor: Some((5000, 4000)),
            ..Raw::new(vec![preview.clone()])
        },
        Raw {
            sensor: Some((104, 82)),
            ..Raw::new(vec![preview.clone()])
        },
    ];
    for (index, raw) in cases.iter().enumerate() {
        assert_eq!(decode(raw, "photo.dng").width(), 100, "case {index}");
    }
}

#[test]
fn a_preview_within_five_percent_of_each_side_covers_the_picture_and_one_pixel_less_does_not() {
    let covers = |width: u32, height: u32| {
        let raw = Raw {
            exif_size: Some((1000, 800)),
            ..Raw::new(vec![jpeg(width, height, 1)])
        };
        let dir = tempfile::tempdir().unwrap();
        decode_from_path(&write(&dir, "photo.dng", &raw.bytes())).is_ok()
    };
    assert!(covers(950, 760));
    assert!(covers(1000, 800));
    assert!(!covers(949, 760));
    assert!(!covers(950, 759));
}

#[test]
fn a_rotated_preview_is_compared_with_the_picture_by_its_longer_and_shorter_side() {
    let raw = Raw {
        exif_size: Some((1000, 800)),
        ..Raw::new(vec![jpeg(800, 1000, 1)])
    };
    assert_eq!(decode(&raw, "photo.dng").width(), 800);
}

#[test]
fn the_header_reports_the_preview_size_without_decoding_it() {
    let raw = full(jpeg(48, 32, 1), (48, 32));
    let dir = tempfile::tempdir().unwrap();
    let header = read_header_from_path(&write(&dir, "photo.dng", &raw.bytes())).unwrap();
    assert_eq!(
        (header.width, header.height, header.reoriented),
        (48, 32, false)
    );
}

#[test]
fn a_preview_named_by_jpeg_interchange_format_in_a_chained_directory_is_found() {
    let preview = jpeg(40, 30, 9);
    let mut tiff = Tiff::new(false);
    let exif_entries = [tiff.long(0xA002, 40), tiff.long(0xA003, 30)];
    let exif_at = tiff.directory(&exif_entries, 0);
    let at = tiff.append(&preview);
    let thumb_entries = [tiff.long(513, at), tiff.long(514, preview.len() as u32)];
    let second = tiff.directory(&thumb_entries, 0);
    let entries = [tiff.ascii(272, "Acme X2"), tiff.long(34665, exif_at)];
    let first = tiff.directory(&entries, second);
    tiff.first(first);
    let dir = tempfile::tempdir().unwrap();
    let image = decode_from_path(&write(&dir, "photo.cr2", &tiff.bytes)).unwrap();
    assert_eq!(
        image.to_rgba8(),
        decode_from_memory(&preview).unwrap().to_rgba8()
    );
}

#[test]
fn an_exif_directory_that_is_also_the_next_directory_is_not_a_loop() {
    let preview = jpeg(40, 30, 5);
    let mut tiff = Tiff::new(false);
    let exif_entries = [tiff.long(0xA002, 40), tiff.long(0xA003, 30)];
    let shared = tiff.directory(&exif_entries, 0);
    let at = tiff.append(&preview);
    let entries = [
        tiff.long(513, at),
        tiff.long(514, preview.len() as u32),
        tiff.long(34665, shared),
    ];
    let first = tiff.directory(&entries, shared);
    tiff.first(first);
    let dir = tempfile::tempdir().unwrap();
    let image = decode_from_path(&write(&dir, "photo.dng", &tiff.bytes)).unwrap();
    assert_eq!((image.width(), image.height()), (40, 30));
}
