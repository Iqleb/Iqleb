use iqleb_core::font::{read_font, write_font, FontFormat, FontLimits};

use super::support::{fixture, outline_versions, read, read_fixture, tables, write};

const SFNT_FIXTURES: [&str; 6] = [
    "latin.ttf",
    "latin-unpadded.ttf",
    "arabic.ttf",
    "cjk.ttf",
    "variable.ttf",
    "cff.otf",
];

#[test]
fn every_sfnt_fixture_round_trips_through_woff2_with_identical_table_bytes() {
    for name in SFNT_FIXTURES {
        let original = read_fixture(name);
        let wrapped = write(&original, FontFormat::Woff2);
        let restored = read(&wrapped);
        assert_eq!(tables(&restored), tables(&original), "{name}");
        assert_eq!(restored.flavor, original.flavor, "{name}");
    }
}

#[test]
fn every_sfnt_fixture_round_trips_through_woff_with_identical_table_bytes() {
    for name in SFNT_FIXTURES {
        let original = read_fixture(name);
        let wrapped = write(&original, FontFormat::Woff);
        let restored = read(&wrapped);
        assert_eq!(tables(&restored), tables(&original), "{name}");
    }
}

#[test]
fn a_woff2_round_trip_rebuilds_the_original_sfnt_file_byte_for_byte() {
    for name in SFNT_FIXTURES {
        let bytes = fixture(name);
        let font = read(&bytes);
        let format = if font.flavor == 0x4F54_544F {
            FontFormat::Otf
        } else {
            FontFormat::Ttf
        };
        let again = write(&read(&write(&font, FontFormat::Woff2)), format);
        assert_eq!(again, bytes, "{name}");
    }
}

#[test]
fn woff_and_woff2_hold_each_other_without_touching_tables() {
    let original = read_fixture("latin.ttf");
    let woff = read(&write(&original, FontFormat::Woff));
    let woff2 = read(&write(&woff, FontFormat::Woff2));
    let back = read(&write(&woff2, FontFormat::Woff));
    assert_eq!(tables(&back), tables(&original));
}

#[test]
fn metadata_and_private_data_survive_between_woff_and_woff2() {
    let source = read_fixture("metadata.woff");
    assert!(source.wrapper.metadata.is_some());
    assert!(source.wrapper.private.is_some());
    let woff2 = read(&write(&source, FontFormat::Woff2));
    assert_eq!(woff2.wrapper.metadata, source.wrapper.metadata);
    assert_eq!(woff2.wrapper.private, source.wrapper.private);
    assert_eq!(woff2.wrapper.version, source.wrapper.version);
    let woff = read(&write(&woff2, FontFormat::Woff));
    assert_eq!(woff.wrapper, source.wrapper);
    assert_eq!(tables(&woff), tables(&source));
}

#[test]
fn metadata_is_dropped_when_the_target_has_no_slot_and_counted() {
    let source = read_fixture("metadata.woff2");
    let notes = iqleb_core::font::dropped_notes(&source, FontFormat::Ttf);
    assert_eq!(notes.len(), 2);
    assert!(iqleb_core::font::dropped_notes(&source, FontFormat::Woff).is_empty());
    let plain = write(&source, FontFormat::Ttf);
    assert!(read(&plain).wrapper.metadata.is_none());
}

#[test]
fn output_is_deterministic() {
    for name in SFNT_FIXTURES {
        let font = read_fixture(name);
        for to in [FontFormat::Woff, FontFormat::Woff2] {
            assert_eq!(
                write(&font, to),
                write(&font, to),
                "{name} to {}",
                to.name()
            );
        }
    }
}

#[test]
fn the_glyf_transform_is_applied_when_it_reconstructs_the_table_exactly() {
    let transformable = write(&read_fixture("latin.fonttools.woff2"), FontFormat::Ttf);
    let font = read(&transformable);
    let wrapped = write(&font, FontFormat::Woff2);
    assert_eq!(outline_versions(&wrapped), (Some(0), Some(0)));
    assert_eq!(tables(&read(&wrapped)), tables(&font));
}

#[test]
fn the_glyf_transform_is_skipped_when_it_could_not_reconstruct_the_table() {
    let wrapped = write(&read_fixture("latin-unpadded.ttf"), FontFormat::Woff2);
    assert_eq!(outline_versions(&wrapped), (Some(3), Some(3)));
}

#[test]
fn cff_fonts_carry_no_outline_transform() {
    let wrapped = write(&read_fixture("cff.otf"), FontFormat::Woff2);
    assert_eq!(outline_versions(&wrapped), (None, None));
}

#[test]
fn a_cff_font_cannot_be_written_as_truetype_nor_the_reverse() {
    let cff = read_fixture("cff.otf");
    let error = write_font(&cff, FontFormat::Ttf).unwrap_err().to_string();
    assert!(error.contains("CFF outlines"), "{error}");
    let truetype = read_fixture("latin.ttf");
    let error = write_font(&truetype, FontFormat::Otf)
        .unwrap_err()
        .to_string();
    assert!(error.contains("TrueType outlines"), "{error}");
}

#[test]
fn the_declared_format_follows_the_outlines_not_the_extension_of_the_data() {
    let (format, _) = read_font(&fixture("cff.otf"), &FontLimits::default()).unwrap();
    assert_eq!(format, FontFormat::Otf);
    let (format, _) = read_font(&fixture("latin.ttf"), &FontLimits::default()).unwrap();
    assert_eq!(format, FontFormat::Ttf);
}

#[test]
fn woff2_output_is_smaller_than_woff_for_every_outline_font() {
    for name in ["latin.ttf", "arabic.ttf", "cjk.ttf"] {
        let font = read_fixture(name);
        let woff = write(&font, FontFormat::Woff).len();
        let woff2 = write(&font, FontFormat::Woff2).len();
        assert!(woff2 < woff, "{name}: {woff2} against {woff}");
    }
}
