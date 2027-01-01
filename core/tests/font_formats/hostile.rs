use crate::common::cut_file::assert_cut_is_seen;
use iqleb_core::font::{read_font, FontError, FontFormat, FontLimits, MAX_TABLES};

use super::support::{fixture, read_fixture, write};

fn refusal(bytes: &[u8]) -> String {
    match read_font(bytes, &FontLimits::default()) {
        Err(FontError::Refused(refusal)) => refusal.code.to_owned(),
        Err(FontError::Damaged(reason)) => format!("damaged: {reason}"),
        Err(other) => panic!("{other}"),
        Ok(_) => panic!("accepted"),
    }
}

fn set_u32(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_be_bytes());
}

fn set_u16(bytes: &mut [u8], at: usize, value: u16) {
    bytes[at..at + 2].copy_from_slice(&value.to_be_bytes());
}

#[test]
fn a_table_offset_beyond_the_file_is_damage() {
    let mut bytes = fixture("latin.ttf");
    set_u32(&mut bytes, 12 + 8, 0x7FFF_FFFF);
    assert!(refusal(&bytes).contains("outside the file"));
}

#[test]
fn a_table_length_beyond_the_file_is_damage() {
    let mut bytes = fixture("latin.ttf");
    let at = bytes.len() as u32;
    set_u32(&mut bytes, 12 + 8, at - 4);
    assert!(refusal(&bytes).starts_with("damaged"));
}

#[test]
fn overlapping_tables_are_damage() {
    let mut bytes = fixture("latin.ttf");
    let first = u32::from_be_bytes(bytes[12 + 8..12 + 12].try_into().unwrap());
    set_u32(&mut bytes, 12 + 16 + 8, first);
    assert!(refusal(&bytes).contains("overlap"));
}

#[test]
fn a_repeated_tag_is_damage() {
    let mut bytes = fixture("latin.ttf");
    let tag: [u8; 4] = bytes[12..16].try_into().unwrap();
    bytes[12 + 16..12 + 20].copy_from_slice(&tag);
    assert!(refusal(&bytes).starts_with("damaged"));
}

#[test]
fn a_table_count_above_the_limit_is_refused() {
    let mut bytes = fixture("latin.ttf");
    set_u16(&mut bytes, 4, (MAX_TABLES + 1) as u16);
    assert_eq!(refusal(&bytes), "font-table-count");
    set_u16(&mut bytes, 4, 0);
    assert!(refusal(&bytes).contains("no tables"));
}

#[test]
fn a_font_collection_is_refused_by_name() {
    let mut bytes = fixture("latin.ttf");
    bytes[..4].copy_from_slice(b"ttcf");
    assert_eq!(refusal(&bytes), "font-collection");
    assert!(collection_message(&bytes).contains(".ttc or .otc extension"));
}

fn collection_message(bytes: &[u8]) -> String {
    match read_font(bytes, &FontLimits::default()) {
        Err(FontError::Refused(refusal)) if refusal.code == "font-collection" => refusal.message,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_wrapped_collection_is_refused_without_advice_to_rename_it() {
    for (name, at, tag, container) in [
        ("metadata.woff", 4, *b"ttcf", "wrapped as WOFF,"),
        ("metadata.woff2", 4, *b"ttcf", "wrapped as WOFF2,"),
        ("latin.eot", 0, *b"ttcf", "wrapped as EOT,"),
        (
            "latin-xor.eot",
            0,
            b"ttcf".map(|b| b ^ 0x50),
            "wrapped as EOT,",
        ),
    ] {
        let mut bytes = fixture(name);
        let at = if at == 0 {
            let size = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
            bytes.len() - size as usize
        } else {
            at
        };
        bytes[at..at + 4].copy_from_slice(&tag);
        let message = collection_message(&bytes);
        assert!(message.contains(container), "{name}: {message}");
        assert!(!message.contains("extension"), "{name}: {message}");
    }
}

#[test]
fn bytes_that_are_not_a_font_are_damage() {
    assert!(refusal(b"hello world, this is text").contains("not a font"));
    assert!(refusal(b"").contains("not a font"));
}

#[test]
fn a_woff_that_declares_a_huge_table_is_refused_before_inflating() {
    let mut bytes = fixture("metadata.woff");
    set_u32(&mut bytes, 44 + 12, 0x7000_0000);
    assert_eq!(refusal(&bytes), "font-table-bytes");
}

#[test]
fn a_woff_that_declares_more_in_total_than_the_budget_is_refused() {
    let bytes = fixture("cjk.fonttools.woff");
    let limits = FontLimits { total_bytes: 1024 };
    match read_font(&bytes, &limits) {
        Err(FontError::Refused(refusal)) => assert_eq!(refusal.code, "font-total-bytes"),
        other => panic!("{other:?}"),
    }
    assert!(FontLimits::for_budget(1 << 20).total_bytes < FontLimits::default().total_bytes);
}

#[test]
fn a_woff_table_that_inflates_to_more_than_declared_is_damage() {
    let mut bytes = fixture("cjk.fonttools.woff");
    let packed = u32::from_be_bytes(bytes[44 + 8..44 + 12].try_into().unwrap());
    let original = u32::from_be_bytes(bytes[44 + 12..44 + 16].try_into().unwrap());
    assert!(packed < original);
    set_u32(&mut bytes, 44 + 12, packed + 1);
    assert!(refusal(&bytes).contains("inflates"));
}

#[test]
fn a_woff_with_a_wrong_declared_length_is_damage() {
    let mut bytes = fixture("metadata.woff");
    let length = bytes.len() as u32;
    set_u32(&mut bytes, 8, length + 4);
    assert!(refusal(&bytes).contains("declares"));
}

#[test]
fn a_woff2_whose_brotli_stream_expands_beyond_the_directory_is_damage() {
    let font = read_fixture("latin.ttf");
    let mut bytes = write(&font, FontFormat::Woff2);
    let at = 48 + 1;
    let original = bytes[at];
    assert!(original & 0x80 == 0 && original > 4);
    bytes[at] = original - 2;
    assert!(refusal(&bytes).starts_with("damaged"));
}

#[test]
fn a_woff2_with_an_unknown_table_transform_is_damage() {
    let font = read_fixture("cff.otf");
    let mut bytes = write(&font, FontFormat::Woff2);
    bytes[48] |= 0x40;
    assert!(refusal(&bytes).contains("transform"));
}

#[test]
fn a_woff2_that_declares_a_huge_stream_is_refused() {
    let mut bytes = write(&read_fixture("cff.otf"), FontFormat::Woff2);
    set_u32(&mut bytes, 16, 0x7000_0000);
    assert_eq!(refusal(&bytes), "font-total-bytes");
}

#[test]
fn a_woff2_with_a_compressed_block_past_the_end_is_damage() {
    let mut bytes = write(&read_fixture("cff.otf"), FontFormat::Woff2);
    set_u32(&mut bytes, 20, 100_000);
    assert!(refusal(&bytes).contains("outside the file"));
}

#[test]
fn no_truncation_of_any_fixture_panics() {
    for name in [
        "latin.ttf",
        "cff.otf",
        "metadata.woff",
        "metadata.woff2",
        "variable.fonttools.woff2",
    ] {
        let bytes = fixture(name);
        for length in 0..bytes.len() {
            let seen = read_font(&bytes[..length], &FontLimits::default()).is_err();
            assert_cut_is_seen(name.rsplit_once('.').unwrap().1, &bytes, length, seen);
        }
    }
}

#[test]
fn no_single_byte_change_of_any_fixture_panics() {
    for name in [
        "latin.ttf",
        "metadata.woff",
        "metadata.woff2",
        "variable.fonttools.woff2",
        "latin.fonttools.woff2",
    ] {
        let bytes = fixture(name);
        for at in 0..bytes.len() {
            for flip in [0xFF_u8, 0x01, 0x80] {
                let mut copy = bytes.clone();
                copy[at] ^= flip;
                let _ = read_font(&copy, &FontLimits::default());
            }
        }
    }
}
