use super::staged_short::{changed, stage};
use crate::read::excel::xls::guard::book_tests::xls_book::record;

pub(super) fn bof(version: u16, substream: u16) -> Vec<u8> {
    let mut body = vec![0u8; 16];
    body[..2].copy_from_slice(&version.to_le_bytes());
    body[2..4].copy_from_slice(&substream.to_le_bytes());
    record(0x0809, &body)
}

fn formula(rgce: &[u8]) -> Vec<u8> {
    let mut body = vec![0u8; 20];
    body.extend((rgce.len() as u16).to_le_bytes());
    body.extend(rgce);
    record(0x0006, &body)
}

fn workbook(version: u16, rgce: &[u8]) -> Vec<u8> {
    let mut stream = bof(version, 5);
    stream.extend(record(0x000A, &[]));
    stream.extend(bof(version, 0x10));
    stream.extend(formula(rgce));
    stream.extend(record(0x000A, &[]));
    stream.resize(4096, 0);
    stream
}

const WIDE: [u8; 7] = [0x17, 2, 1, 0x3D, 0xD8, 0x00, 0xDE];

fn untouched(version: u16, rgce: &[u8]) -> bool {
    stage(&workbook(version, rgce)).unwrap().1.is_none()
}

#[test]
fn a_biff8_wide_literal_is_staged_with_an_empty_token_count_only() {
    let (original, copy) = stage(&workbook(0x0600, &WIDE)).unwrap();
    let copy = copy.unwrap();
    let changed = changed(&original, &copy);
    assert_eq!(changed.len(), 1);
    assert_eq!(original[changed[0]], WIDE.len() as u8);
    assert_eq!(copy[changed[0]], 0);
}

#[test]
fn a_workbook_that_is_not_biff8_is_not_rewritten() {
    for version in [0x0500, 0x0200] {
        assert!(untouched(version, &WIDE));
    }
}

#[test]
fn an_unsizable_token_before_a_wide_literal_leaves_the_workbook_alone() {
    for lead in [0x00u8, 0x18, 0x1A, 0x80] {
        let rgce = [vec![lead], WIDE.to_vec()].concat();
        assert!(untouched(0x0600, &rgce), "{lead:#x}");
    }
}

#[test]
fn a_narrow_literal_leaves_the_workbook_alone() {
    assert!(untouched(0x0600, &[0x17, 2, 0, b'a', b'b']));
}

#[test]
fn a_stream_that_does_not_open_with_a_bof_is_not_rewritten() {
    let mut stream = record(0x0042, &[0x00, 0x06]);
    stream.extend(formula(&WIDE));
    stream.extend(record(0x000A, &[]));
    stream.resize(4096, 0);
    assert!(!matches!(stage(&stream), Ok((_, Some(_)))));
}

fn name_workbook(name: &[u8], rgce: &[u8]) -> Vec<u8> {
    let mut stream = bof(0x0600, 5);
    stream.extend(record(0x0018, name));
    stream.extend(record(0x000A, &[]));
    stream.extend(bof(0x0600, 0x10));
    stream.extend(formula(rgce));
    stream.extend(record(0x000A, &[]));
    stream.resize(4096, 0);
    stream
}

fn name_body(length: usize, declared: u16) -> Vec<u8> {
    let mut body = vec![0xAA; length];
    body[3] = 0;
    if length >= 6 {
        body[4..6].copy_from_slice(&declared.to_le_bytes());
    }
    body
}

#[test]
fn a_name_record_that_holds_its_declared_formula_bytes_is_not_rewritten() {
    for declared in [0, 3, 14, 15] {
        let body = name_body(15 + usize::from(declared), declared);
        let (_, copy) = stage(&name_workbook(&body, &[0x1E, 7, 0])).unwrap();
        assert!(copy.is_none(), "{declared}");
    }
}

#[test]
fn a_name_record_that_declares_more_than_it_holds_is_staged_with_its_record_id_changed_only() {
    for length in [14, 15] {
        let stream = name_workbook(&name_body(length, 0xFFFF), &[0x1E, 7, 0]);
        let (original, copy) = stage(&stream).unwrap();
        let changed = changed(&original, &copy.unwrap());
        assert_eq!(changed.len(), 2, "{length}");
        assert_eq!(changed[1], changed[0] + 1, "{length}");
    }
}
