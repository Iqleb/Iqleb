use iqleb_core::font::{read_eot, read_font, FontError, FontFormat, FontLimits, FontNote};

use super::support::*;

const FLAGS_AT: usize = 12;
const MAGIC_AT: usize = 34;
const FAMILY_SIZE_AT: usize = 82;

const XOR: u32 = 0x1000_0000;
const COMPRESSED: u32 = 0x4;

fn put_le32(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn put_le16(bytes: &mut [u8], at: usize, value: u16) {
    bytes[at..at + 2].copy_from_slice(&value.to_le_bytes());
}

#[test]
fn a_well_formed_eot_of_every_version_is_accepted_as_a_truetype_font() {
    for name in ["latin.eot", "latin-xor.eot", "latin-v1.eot", "latin-v2.eot"] {
        let (format, font) = read_font(&fixture(name), &FontLimits::default()).unwrap();
        assert_eq!(format, FontFormat::Ttf, "{name}");
        assert!(font.table(b"glyf").is_some(), "{name}");
    }
}

#[test]
fn an_eot_size_that_disagrees_with_the_file_is_damage() {
    for delta in [-1_i64, 1, 4096] {
        let mut bytes = fixture("latin.eot");
        let declared = (bytes.len() as i64 + delta) as u32;
        put_le32(&mut bytes, 0, declared);
        damaged(&bytes, "length");
    }
}

#[test]
fn a_font_data_size_beyond_the_file_is_damage() {
    for size in [u32::MAX, 1 << 30, 100_000] {
        let mut bytes = fixture("latin.eot");
        put_le32(&mut bytes, 4, size);
        damaged(&bytes, "font data");
    }
}

#[test]
fn an_empty_font_data_is_damage() {
    let mut bytes = fixture("latin.eot");
    put_le32(&mut bytes, 4, 0);
    assert_ne!(outcome(&bytes), "accepted");
}

#[test]
fn an_unknown_version_is_damage() {
    for version in [0, 0x0001_0001, 0x0002_0003, 0x0003_0000, u32::MAX] {
        let mut bytes = fixture("latin.eot");
        put_le32(&mut bytes, 8, version);
        match read_eot(&bytes, &FontLimits::default()) {
            Err(FontError::Damaged(reason)) => assert!(reason.contains("version"), "{reason}"),
            other => panic!("{other:?}"),
        }
        assert_ne!(outcome(&bytes), "accepted");
    }
}

#[test]
fn a_wrong_magic_number_is_not_a_font() {
    let mut bytes = fixture("latin.eot");
    put_le16(&mut bytes, MAGIC_AT, 0x1234);
    damaged(&bytes, "not a font file");
}

#[test]
fn a_name_size_beyond_the_header_is_damage() {
    for size in [0xFFFF_u16, 0x8000, 4000] {
        let mut bytes = fixture("latin.eot");
        put_le16(&mut bytes, FAMILY_SIZE_AT, size);
        assert_ne!(outcome(&bytes), "accepted", "{size}");
    }
}

#[test]
fn a_header_that_ends_before_the_font_data_is_damage() {
    let mut bytes = fixture("latin.eot");
    let size = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    put_le32(&mut bytes, 4, size - 8);
    damaged(&bytes, "header");
}

#[test]
fn a_root_string_size_beyond_the_file_is_damage() {
    let font = single_font();
    let mut bytes = eot(0x0002_0001, 0, b"", &font);
    let at = bytes.len() - font.len() - 2;
    put_le16(&mut bytes, at, 0xFFFF);
    assert_ne!(outcome(&bytes), "accepted");
}

#[test]
fn an_eudc_size_beyond_the_file_is_damage() {
    let font = single_font();
    let mut bytes = eot(0x0002_0002, 0, b"", &font);
    let at = bytes.len() - font.len() - 4;
    put_le32(&mut bytes, at, u32::MAX);
    assert_ne!(outcome(&bytes), "accepted");
}

#[test]
fn a_signature_size_beyond_the_file_is_damage() {
    let font = single_font();
    let mut bytes = eot(0x0002_0002, 0, b"", &font);
    let at = bytes.len() - font.len() - 10;
    put_le16(&mut bytes, at, 0xFFFF);
    assert_ne!(outcome(&bytes), "accepted");
}

#[test]
fn microtype_express_compression_is_refused_by_name_with_the_reason() {
    let result = read_font(&fixture("latin-mtx.eot"), &FontLimits::default());
    let Err(FontError::Refused(refusal)) = result else {
        panic!("latin-mtx.eot was not refused");
    };
    assert_eq!(refusal.code, "font-eot-compressed");
    assert!(refusal.message.contains("MicroType Express"));
    assert!(refusal.message.contains("patent"));
    let font = single_font();
    for flags in [COMPRESSED, COMPRESSED | XOR] {
        let bytes = eot(0x0002_0001, flags, b"", &font);
        assert_eq!(outcome(&bytes), "font-eot-compressed", "{flags:#x}");
    }
}

#[test]
fn the_xor_flag_on_data_that_is_not_xored_decodes_to_damage() {
    let mut bytes = fixture("latin.eot");
    put_le32(&mut bytes, FLAGS_AT, XOR);
    damaged(&bytes, "not a TrueType or OpenType font");
}

#[test]
fn font_data_that_is_a_collection_or_another_eot_is_not_unwrapped() {
    let collection = collection(&[SINGLE, OTHER]);
    assert_eq!(
        outcome(&eot(0x0002_0001, 0, b"", &collection)),
        "font-collection"
    );
    let inner = eot(0x0002_0001, 0, b"", &single_font());
    damaged(
        &eot(0x0002_0001, 0, b"", &inner),
        "not a TrueType or OpenType font",
    );
}

#[test]
fn font_data_above_the_total_limit_is_refused_by_name() {
    let limits = FontLimits { total_bytes: 64 };
    let result = read_font(&fixture("latin.eot"), &limits);
    assert!(matches!(
        result,
        Err(FontError::Refused(refusal)) if refusal.code == "font-total-bytes"
    ));
}

#[test]
fn the_root_string_eudc_font_are_reported_when_dropped() {
    let (_, plain) = read_font(&fixture("latin.eot"), &FontLimits::default()).unwrap();
    assert!(plain.wrapper.lost.is_empty());
    let (_, rich) = read_font(&fixture("latin-v2.eot"), &FontLimits::default()).unwrap();
    assert_eq!(
        rich.wrapper.lost,
        [FontNote::EotRootStringDropped, FontNote::EotEudcDropped]
    );
}

#[test]
fn every_truncation_of_an_eot_is_refused_without_a_panic() {
    for name in ["latin.eot", "latin-v1.eot", "latin-v2.eot", "latin-mtx.eot"] {
        let bytes = fixture(name);
        for length in 0..bytes.len() {
            assert_ne!(outcome(&bytes[..length]), "accepted", "{name} {length}");
        }
    }
}

#[test]
fn every_header_byte_of_an_eot_can_change_without_a_panic() {
    for name in ["latin.eot", "latin-v2.eot"] {
        let bytes = fixture(name);
        for at in 0..300 {
            for value in [0x00, 0x01, 0x7F, 0x80, 0xFF] {
                let mut changed = bytes.clone();
                changed[at] = value;
                let _ = outcome(&changed);
            }
        }
    }
}

fn with_gap(gap: &[u8]) -> Vec<u8> {
    let font = fixture("latin.ttf");
    let mut bytes = fixture("latin-v1.eot");
    let at = bytes.len() - font.len();
    bytes.splice(at - 2..at, gap.iter().copied());
    let size = bytes.len() as u32;
    put_le32(&mut bytes, 0, size);
    bytes
}

#[test]
fn a_version_one_header_may_be_followed_by_two_zero_bytes_and_nothing_else() {
    assert_eq!(outcome(&with_gap(&[])), "accepted");
    assert_eq!(outcome(&with_gap(&[0, 0])), "accepted");
    for gap in [&[0_u8][..], &[0, 1], &[1, 0], &[1, 1], &[0, 0, 0]] {
        damaged(&with_gap(gap), "unexplained");
    }
}

#[test]
fn font_data_larger_than_its_tables_is_held_to_the_total_limit() {
    let mut font = fixture("latin.ttf");
    font.extend_from_slice(&[0; 4096]);
    let bytes = eot(0x0001_0000, 0, &[], &font);
    let limits = FontLimits { total_bytes: 3000 };
    assert!(matches!(
        read_font(&bytes, &limits),
        Err(FontError::Refused(refusal)) if refusal.code == "font-total-bytes"
    ));
}

#[test]
fn an_eudc_font_larger_than_sixty_five_thousand_bytes_is_skipped_and_reported() {
    let font = fixture("latin.ttf");
    let mut bytes = eot(0x0002_0002, 0, &[], &font);
    let header_end = bytes.len() - font.len();
    put_le32(&mut bytes, header_end - 4, 0x1_0000);
    bytes.splice(header_end..header_end, std::iter::repeat_n(0xAA, 0x1_0000));
    let size = bytes.len() as u32;
    put_le32(&mut bytes, 0, size);
    let (_, read) = read_font(&bytes, &FontLimits::default()).unwrap();
    assert_eq!(read.wrapper.lost, [FontNote::EotEudcDropped]);
}

#[test]
fn a_version_two_two_signature_is_skipped_and_reported() {
    let font = fixture("latin.ttf");
    let mut bytes = eot(0x0002_0002, 0, &[], &font);
    let header_end = bytes.len() - font.len();
    bytes[header_end - 10..header_end - 8].copy_from_slice(&3_u16.to_le_bytes());
    bytes.splice(header_end - 8..header_end - 8, [0xAA; 3]);
    let size = bytes.len() as u32;
    put_le32(&mut bytes, 0, size);
    let (_, read) = read_font(&bytes, &FontLimits::default()).unwrap();
    assert_eq!(read.wrapper.lost, [FontNote::EotSignatureDropped]);
}
