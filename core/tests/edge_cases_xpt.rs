use iqleb_core::OutputFormat;

use crate::common::edge_cases::{assert_cut, refused, run};

const WHOLE: &[u8] = include_bytes!("fixtures/xpt/numbers_v5.xpt");

fn assert_refused(bytes: &[u8]) {
    refused("case.xpt", bytes, OutputFormat::Csv);
}

fn assert_convert_refused(bytes: &[u8]) {
    let outcome = run("case.xpt", bytes, OutputFormat::Csv);
    assert!(outcome.converted.is_err(), "{} bytes", bytes.len());
}

fn settles(bytes: &[u8]) {
    run("case.xpt", bytes, OutputFormat::Csv);
}

#[test]
fn the_unchanged_file_converts() {
    let outcome = run("case.xpt", WHOLE, OutputFormat::Csv);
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
fn a_cut_header_is_refused() {
    for length in (0..640).step_by(11) {
        assert_convert_refused(&WHOLE[..length]);
    }
}

#[test]
fn later_truncations_return_a_clean_result() {
    for length in (640..WHOLE.len()).step_by(7) {
        assert_cut("case.xpt", WHOLE, length, OutputFormat::Csv);
    }
}

#[test]
fn damaged_header_records_are_refused() {
    for at in [0, 20, 240] {
        let mut bytes = WHOLE.to_vec();
        bytes[at] = b'?';
        assert_convert_refused(&bytes);
    }
}

#[test]
fn every_damaged_record_block_returns_a_clean_result() {
    for start in (240..WHOLE.len()).step_by(80) {
        for value in [b'9', b' ', 0xFF] {
            let mut bytes = WHOLE.to_vec();
            let end = (start + 80).min(bytes.len());
            bytes[start..end].fill(value);
            settles(&bytes);
        }
    }
}
