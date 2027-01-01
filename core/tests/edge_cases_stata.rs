use iqleb_core::OutputFormat;

use crate::common::edge_cases::{assert_cut, refused, run};

const WHOLE: &[u8] = include_bytes!("fixtures/stata/numbers_114_le.dta");

fn assert_refused(bytes: &[u8]) {
    refused("case.dta", bytes, OutputFormat::Csv);
}

fn assert_convert_refused(bytes: &[u8]) {
    let outcome = run("case.dta", bytes, OutputFormat::Csv);
    assert!(outcome.converted.is_err(), "{} bytes", bytes.len());
}

fn settles(bytes: &[u8]) {
    run("case.dta", bytes, OutputFormat::Csv);
}

#[test]
fn the_unchanged_file_converts() {
    let outcome = run("case.dta", WHOLE, OutputFormat::Csv);
    outcome.inspected.unwrap();
    assert!(outcome.converted.unwrap().rows > 0);
}

#[test]
fn empty_and_foreign_content_is_refused() {
    let hostile: [&[u8]; 5] = [
        b"",
        b"x",
        b"plain words in a data file\n",
        b"PK\x03\x04\x14\x00\x00\x00",
        &[0xFF; 256],
    ];
    for bytes in hostile {
        assert_refused(bytes);
    }
}

#[test]
fn every_single_byte_damage_in_the_leading_bytes_returns_a_clean_result() {
    for at in 0..160 {
        for value in [0x00, 0x7F, 0xFF] {
            let mut bytes = WHOLE.to_vec();
            bytes[at] = value;
            settles(&bytes);
        }
    }
}

#[test]
fn a_cut_header_or_row_is_refused() {
    for length in (0..600).step_by(7) {
        assert_convert_refused(&WHOLE[..length]);
    }
}

#[test]
fn later_truncations_return_a_clean_result() {
    for length in (600..WHOLE.len()).step_by(13) {
        assert_cut("case.dta", WHOLE, length, OutputFormat::Csv);
    }
}

#[test]
fn an_unknown_release_or_byte_order_is_refused() {
    for release in [0u8, 99, 112, 200, 255] {
        let mut bytes = WHOLE.to_vec();
        bytes[0] = release;
        assert_refused(&bytes);
    }
    let mut bytes = WHOLE.to_vec();
    bytes[1] = 9;
    assert_refused(&bytes);
}

#[test]
fn impossible_column_and_row_counts_are_refused() {
    let mut columns = WHOLE.to_vec();
    columns[4..6].copy_from_slice(&u16::MAX.to_le_bytes());
    assert_convert_refused(&columns);
    for count in [-1i32, i32::MAX, i32::MIN] {
        let mut rows = WHOLE.to_vec();
        rows[6..10].copy_from_slice(&count.to_le_bytes());
        assert_convert_refused(&rows);
    }
}
