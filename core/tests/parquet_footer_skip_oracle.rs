use crate::common::parquet_footer::{csv_of, footer_range, parquet_bytes};
use arrow::array::{Int64Array, RecordBatch};
use parquet::file::metadata::ParquetMetaDataReader;
use std::sync::Arc;

const REFUSAL: &str = "expected Parquet: the footer is damaged";

fn plain_bytes() -> Vec<u8> {
    let column = Int64Array::from_iter_values(1..=3);
    let batch = RecordBatch::try_from_iter(vec![("a", Arc::new(column) as _)]).unwrap();
    parquet_bytes(&batch, None)
}

fn varint(mut value: u64) -> Vec<u8> {
    let mut out = Vec::new();
    while value >= 0x80 {
        out.push((value & 0x7F) as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
    out
}

fn field(code: u8, value: &[u8]) -> Vec<u8> {
    let mut out = vec![code];
    out.extend(varint(200));
    out.extend_from_slice(value);
    out
}

fn with_extra(bytes: &[u8], extra: &[u8]) -> Vec<u8> {
    let footer = footer_range(bytes);
    let mut metadata = bytes[footer.clone()].to_vec();
    assert_eq!(metadata.pop(), Some(0));
    metadata.extend_from_slice(extra);
    metadata.push(0);
    let mut out = bytes[..footer.start].to_vec();
    out.extend_from_slice(&metadata);
    out.extend_from_slice(&(metadata.len() as u32).to_le_bytes());
    out.extend_from_slice(b"PAR1");
    out
}

fn nested_structs(levels: usize) -> Vec<u8> {
    let mut value = vec![0x00];
    for _ in 1..levels {
        value = [vec![0x1C], value, vec![0x00]].concat();
    }
    value
}

fn nested_lists(levels: usize) -> Vec<u8> {
    let mut value = vec![0x03];
    for _ in 1..levels {
        value = [vec![0x19], value].concat();
    }
    value
}

fn oracle_accepts(bytes: &[u8]) -> bool {
    ParquetMetaDataReader::decode_metadata(&bytes[footer_range(bytes)]).is_ok()
}

fn assert_decision(name: &str, extra: &[u8], refusal: Option<&str>, oracle_agrees: bool) {
    let bytes = with_extra(&plain_bytes(), extra);
    assert_eq!(
        oracle_accepts(&bytes),
        refusal.is_none() || !oracle_agrees,
        "oracle: {name}"
    );
    match (csv_of(&bytes), refusal) {
        (Ok(csv), None) => assert_eq!(csv, "a\n1\n2\n3\n", "{name}"),
        (Err(error), Some(reason)) => {
            assert!(error.to_string().ends_with(REFUSAL), "{name}: {error}");
            assert!(
                error
                    .fields()
                    .iter()
                    .any(|(key, value)| *key == "innerMessage" && value == reason),
                "{name}: {error}"
            );
        }
        (result, _) => panic!("{name}: {result:?}"),
    }
}

const DEPTH: Option<&str> = Some("maximum skip depth reached");
const BAD: Option<&str> = Some("bad data");
const EOF: Option<&str> = Some("end of file");

#[test]
fn unknown_nesting_is_skipped_to_the_depth_limit_and_refused_one_level_past_it() {
    for (name, code, nested) in [
        ("struct", 0x0C, nested_structs as fn(usize) -> Vec<u8>),
        ("list", 0x09, nested_lists as fn(usize) -> Vec<u8>),
    ] {
        for (levels, refusal, oracle_agrees) in [
            (1, None, true),
            (2, None, true),
            (62, None, true),
            (63, None, true),
            (64, DEPTH, false),
            (65, DEPTH, true),
            (100, DEPTH, true),
        ] {
            assert_decision(
                &format!("{name} {levels}"),
                &field(code, &nested(levels)),
                refusal,
                oracle_agrees,
            );
        }
    }
}

#[test]
fn an_unknown_integer_is_skipped_for_every_varint_length_up_to_ten_bytes() {
    for length in 1..=10usize {
        let mut value = vec![0x80; length - 1];
        value.push(0x01);
        for code in [0x04, 0x05, 0x06] {
            assert_decision(
                &format!("int {code} of {length} bytes"),
                &field(code, &value),
                None,
                true,
            );
        }
    }
    assert_decision(
        "max u64 varint",
        &field(0x06, &varint(u64::MAX)),
        None,
        true,
    );
}

#[test]
fn an_unknown_integer_whose_varint_runs_past_ten_bytes_is_refused() {
    for extra in [10usize, 11] {
        let mut value = vec![0x80; extra];
        value.push(0x01);
        for code in [0x04, 0x05, 0x06] {
            assert_decision(
                &format!("int {code} of {} bytes", extra + 1),
                &field(code, &value),
                BAD,
                false,
            );
        }
    }
    assert_decision("cut varint", &field(0x06, &[0x80, 0x80]), EOF, true);
}

#[test]
fn an_unknown_double_takes_eight_bytes() {
    assert_decision("double", &field(0x07, &1.5f64.to_le_bytes()), None, true);
    assert_decision(
        "short double",
        &field(0x07, &1.5f64.to_le_bytes()[..7]),
        EOF,
        true,
    );
}

#[test]
fn an_unknown_binary_is_skipped_by_its_declared_length() {
    assert_decision("empty", &field(0x08, &[0]), None, true);
    assert_decision("three", &field(0x08, b"\x03abc"), None, true);
    assert_decision(
        "two hundred",
        &field(0x08, &[varint(200), vec![b'x'; 200]].concat()),
        None,
        true,
    );
    assert_decision("one byte past the end", &field(0x08, b"\x04abc"), EOF, true);
    assert_decision(
        "far past the end",
        &field(0x08, &varint(1 << 40)),
        EOF,
        true,
    );
}

#[test]
fn an_unknown_small_integer_and_bool_are_skipped() {
    assert_decision("i8", &field(0x03, &[0x7F]), None, true);
    assert_decision("true", &field(0x01, &[]), None, true);
    assert_decision("false", &field(0x02, &[]), None, true);
}
