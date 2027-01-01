use iqleb_core::font::{read_font, FontError, FontFormat, FontLimits};

use super::support::{fixture, read, read_fixture, tables, write};

fn without(tables: Vec<([u8; 4], Vec<u8>)>, skipped: &[&[u8; 4]]) -> Vec<([u8; 4], Vec<u8>)> {
    tables
        .into_iter()
        .filter(|(tag, _)| !skipped.contains(&tag))
        .collect()
}

#[test]
fn woff_files_from_another_producer_unpack_to_the_original_tables() {
    for (woff, source) in [
        ("latin.fonttools.woff", "latin.ttf"),
        ("arabic.fonttools.woff", "arabic.ttf"),
        ("cjk.fonttools.woff", "cjk.ttf"),
    ] {
        assert_eq!(
            tables(&read_fixture(woff)),
            tables(&read_fixture(source)),
            "{woff}"
        );
    }
}

#[test]
fn woff2_files_from_another_producer_keep_every_table_but_the_rebuilt_ones() {
    let skipped: [&[u8; 4]; 3] = [b"glyf", b"loca", b"head"];
    for (woff2, source) in [
        ("latin.fonttools.woff2", "latin.ttf"),
        ("arabic.fonttools.woff2", "arabic.ttf"),
        ("cjk.fonttools.woff2", "cjk.ttf"),
        ("variable.fonttools.woff2", "variable.ttf"),
    ] {
        let unpacked = read_fixture(woff2);
        let original = read_fixture(source);
        assert_eq!(
            without(tables(&unpacked), &skipped),
            without(tables(&original), &skipped),
            "{woff2}"
        );
        for tag in [b"glyf", b"loca"] {
            let rebuilt = unpacked.table(tag).unwrap();
            let expected = original.table(tag).unwrap();
            assert!(
                rebuilt.len().abs_diff(expected.len()) <= expected.len() / 4,
                "{woff2}"
            );
        }
    }
}

#[test]
fn a_cff_woff2_from_another_producer_unpacks_to_the_original_tables() {
    let skipped: [&[u8; 4]; 1] = [b"head"];
    assert_eq!(
        without(tables(&read_fixture("cff.fonttools.woff2")), &skipped),
        without(tables(&read_fixture("cff.otf")), &skipped)
    );
}

#[test]
fn an_unpacked_foreign_woff2_is_stable_under_a_second_round_trip() {
    for name in [
        "latin.fonttools.woff2",
        "arabic.fonttools.woff2",
        "cjk.fonttools.woff2",
        "variable.fonttools.woff2",
    ] {
        let first = read_fixture(name);
        let again = read(&write(&first, FontFormat::Woff2));
        assert_eq!(tables(&again), tables(&first), "{name}");
        let sfnt = read(&write(&first, FontFormat::Ttf));
        let skipped: [&[u8; 4]; 1] = [b"head"];
        assert_eq!(
            without(tables(&sfnt), &skipped),
            without(tables(&first), &skipped),
            "{name}"
        );
        let (head, rewritten) = (first.table(b"head").unwrap(), sfnt.table(b"head").unwrap());
        assert_eq!(head[..8], rewritten[..8], "{name}");
        assert_eq!(head[12..], rewritten[12..], "{name}");
    }
}

fn with_stated_glyf_size(size: u32) -> Vec<u8> {
    let mut bytes = fixture("latin.fonttools.woff2");
    let entry = |size: u32| [10, (size >> 7) as u8 | 0x80, (size & 0x7F) as u8];
    let original = read(&bytes).table(b"glyf").unwrap().len() as u32;
    let at = bytes
        .windows(3)
        .position(|window| window == entry(original))
        .unwrap();
    bytes[at..at + 3].copy_from_slice(&entry(size));
    bytes
}

#[test]
fn a_woff2_that_states_the_size_of_a_differently_packed_glyf_reads_like_the_original() {
    let expected = tables(&read_fixture("latin.fonttools.woff2"));
    for size in [1460, 1580] {
        assert_eq!(tables(&read(&with_stated_glyf_size(size))), expected);
    }
}

#[test]
fn the_rebuilt_tables_of_a_woff2_are_held_to_the_total_limit_whatever_it_states() {
    let mut bytes = with_stated_glyf_size(128);
    bytes[16..20].fill(0);
    let total: usize = read(&bytes)
        .tables
        .iter()
        .map(|table| table.data.len())
        .sum();
    let read_within = |total_bytes| read_font(&bytes, &FontLimits { total_bytes });
    assert!(read_within(total as u64).is_ok());
    assert!(matches!(
        read_within(total as u64 - 1),
        Err(FontError::Refused(refusal)) if refusal.code == "font-total-bytes"
    ));
}
