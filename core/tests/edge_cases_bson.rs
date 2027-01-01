use iqleb_core::OutputFormat;

use crate::common::edge_cases::{refused, run};
use crate::edge_cases_cbor::CBOR;
use crate::edge_cases_msgpack::MSGPACK;

#[derive(Clone, Copy)]
pub(super) struct Records {
    pub(super) name: &'static str,
    pub(super) whole: &'static [u8],
}

impl Records {
    pub(super) fn refuses(self, bytes: &[u8]) {
        refused(self.name, bytes, OutputFormat::Json);
    }

    pub(super) fn settles(self, bytes: &[u8]) {
        run(self.name, bytes, OutputFormat::Json);
    }

    fn rows(self, bytes: &[u8]) -> u64 {
        let outcome = run(self.name, bytes, OutputFormat::Json);
        outcome.inspected.expect(self.name);
        outcome.converted.expect(self.name).rows
    }
}

const BSON: Records = Records {
    name: "case.bson",
    whole: b"\x0e\0\0\0\x02a\0\x02\0\0\0x\0\0",
};
const FORMATS: [Records; 3] = [BSON, CBOR, MSGPACK];

#[test]
fn a_whole_file_converts_one_row() {
    for format in FORMATS {
        assert_eq!(format.rows(format.whole), 1, "{}", format.name);
        assert_eq!(format.rows(&format.whole.repeat(3)), 3, "{}", format.name);
    }
}

#[test]
fn every_truncation_is_refused() {
    for format in FORMATS {
        for length in 0..format.whole.len() {
            format.refuses(&format.whole[..length]);
        }
    }
}

#[test]
fn a_truncated_second_record_is_refused() {
    for format in FORMATS {
        let both = format.whole.repeat(2);
        for length in format.whole.len() + 1..both.len() {
            format.refuses(&both[..length]);
        }
    }
}

#[test]
fn every_single_byte_and_single_byte_damage_returns_a_clean_result() {
    for format in FORMATS {
        for byte in 0..=u8::MAX {
            format.settles(&[byte]);
        }
        for at in 0..format.whole.len() {
            for value in [0x00, 0x7F, 0x80, 0xC1, 0xFF] {
                let mut bytes = format.whole.to_vec();
                bytes[at] = value;
                format.settles(&bytes);
            }
        }
    }
}

fn document(body: &[u8]) -> Vec<u8> {
    let mut bytes = (body.len() as i32 + 5).to_le_bytes().to_vec();
    bytes.extend_from_slice(body);
    bytes.push(0);
    bytes
}

#[test]
fn impossible_document_lengths_are_refused() {
    for length in [-1, 0, 4, i32::MIN, i32::MAX, 15, 13] {
        let mut bytes = BSON.whole.to_vec();
        bytes[..4].copy_from_slice(&length.to_le_bytes());
        BSON.refuses(&bytes);
    }
}

#[test]
fn impossible_string_binary_and_child_lengths_are_refused() {
    for length in [-1, 0, i32::MIN, i32::MAX] {
        for kind in [0x02u8, 0x03, 0x04] {
            let mut body = vec![kind, b'a', 0];
            body.extend_from_slice(&length.to_le_bytes());
            BSON.refuses(&document(&body));
        }
    }
    for length in [-1, i32::MIN, i32::MAX] {
        let mut body = vec![0x05, b'a', 0];
        body.extend_from_slice(&length.to_le_bytes());
        body.push(0);
        BSON.refuses(&document(&body));
    }
}

#[test]
fn deeply_nested_documents_are_refused() {
    let mut nested = document(b"");
    for _ in 0..1000 {
        let mut body = vec![0x03, b'a', 0];
        body.extend_from_slice(&nested);
        nested = document(&body);
    }
    BSON.refuses(&nested);
}

#[test]
fn unknown_types_unterminated_keys_and_invalid_text_are_refused() {
    for body in [
        &b"\x20a\0"[..],
        b"\x02a",
        b"\x02\xff\0\x02\0\0\0x\0",
        b"\x02a\0\x02\0\0\0\xff\0",
        b"\x02a\0\x02\0\0\0xy",
    ] {
        BSON.refuses(&document(body));
    }
}

#[test]
fn duplicate_keys_and_non_finite_numbers_return_a_clean_result() {
    BSON.settles(&document(b"\x08a\0\0\x08a\0\x01"));
    for value in [f64::NAN, f64::INFINITY] {
        let mut body = b"\x01a\0".to_vec();
        body.extend_from_slice(&value.to_le_bytes());
        BSON.settles(&document(&body));
    }
}
