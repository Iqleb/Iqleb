use super::support::{bson_doc, bson_string, column_types, rows, write};
use serde_json::json;

fn one(dir: &std::path::Path, name: &str, elements: &[(u8, &str, Vec<u8>)]) -> std::path::PathBuf {
    write(dir, name, &bson_doc(elements))
}

fn decimal128(negative: bool, coefficient: u128, exponent: i32) -> Vec<u8> {
    let biased = (exponent + 6176) as u128;
    let bits = (u128::from(negative) << 127) | (biased << 113) | coefficient;
    bits.to_le_bytes().to_vec()
}

#[test]
fn scalars_are_read() {
    let dir = tempfile::tempdir().unwrap();
    let elements = [
        (0x01, "double", 2.5f64.to_le_bytes().to_vec()),
        (0x02, "string", bson_string("héllo")),
        (0x08, "yes", vec![1]),
        (0x08, "no", vec![0]),
        (0x0a, "nothing", vec![]),
        (0x10, "int32", (-7i32).to_le_bytes().to_vec()),
        (0x12, "int64", i64::MAX.to_le_bytes().to_vec()),
    ];
    assert_eq!(
        rows(&one(dir.path(), "scalars.bson", &elements)),
        vec![json!({
            "double": 2.5, "string": "héllo", "yes": true, "no": false,
            "nothing": null, "int32": -7, "int64": i64::MAX
        })]
    );
}

#[test]
fn binary_values_of_any_subtype_stay_binary_columns() {
    let dir = tempfile::tempdir().unwrap();
    let blob = [3i32.to_le_bytes().to_vec(), vec![0x00], vec![1, 2, 3]].concat();
    let uuid = [4i32.to_le_bytes().to_vec(), vec![0x04], vec![9, 8, 7, 6]].concat();
    let path = one(
        dir.path(),
        "blob.bson",
        &[(0x05, "blob", blob), (0x05, "uuid", uuid)],
    );
    assert_eq!(
        column_types(&path),
        vec![
            ("blob".to_string(), "binary".to_string()),
            ("uuid".to_string(), "binary".to_string())
        ]
    );
    assert_eq!(
        rows(&path),
        vec![json!({"blob": "base64:AQID", "uuid": "base64:CQgHBg=="})]
    );
}

#[test]
fn datetime_becomes_a_timestamp_column() {
    let dir = tempfile::tempdir().unwrap();
    let millis = 1_700_000_000_500i64.to_le_bytes().to_vec();
    let before = (-1i64).to_le_bytes().to_vec();
    let path = one(
        dir.path(),
        "time.bson",
        &[(0x09, "when", millis), (0x09, "before", before)],
    );
    assert_eq!(
        column_types(&path),
        vec![
            ("when".to_string(), "timestamp".to_string()),
            ("before".to_string(), "timestamp".to_string())
        ]
    );
    assert_eq!(
        rows(&path),
        vec![json!({"when": "2023-11-14T22:13:20.500", "before": "1969-12-31T23:59:59.999"})]
    );
}

#[test]
fn object_id_is_read_as_its_24_digit_hex_text() {
    let dir = tempfile::tempdir().unwrap();
    let id: Vec<u8> = (0..12).map(|i| 0x10 + i).collect();
    let path = one(dir.path(), "id.bson", &[(0x07, "_id", id)]);
    assert_eq!(
        rows(&path),
        vec![json!({"_id": "101112131415161718191a1b"})]
    );
    assert_eq!(
        column_types(&path),
        vec![("_id".to_string(), "string".to_string())]
    );
}

#[test]
fn decimal128_is_read_as_its_exact_decimal_text() {
    let dir = tempfile::tempdir().unwrap();
    let elements = [
        (0x13, "whole", decimal128(false, 1, 0)),
        (0x13, "fraction", decimal128(false, 12345, -2)),
        (0x13, "negative", decimal128(true, 5, -9)),
        (0x13, "scaled", decimal128(false, 12, 3)),
        (0x13, "trailing", decimal128(false, 150, -2)),
    ];
    assert_eq!(
        rows(&one(dir.path(), "decimal.bson", &elements)),
        vec![json!({
            "whole": "1", "fraction": "123.45", "negative": "-5E-9",
            "scaled": "1.2E+4", "trailing": "1.50"
        })]
    );
}

#[test]
fn decimal128_infinity_and_nan_are_read_as_text() {
    let dir = tempfile::tempdir().unwrap();
    let infinity = (0x78u128 << 120).to_le_bytes().to_vec();
    let nan = (0x7cu128 << 120).to_le_bytes().to_vec();
    let negative = ((0xf8u128) << 120).to_le_bytes().to_vec();
    let elements = [
        (0x13, "inf", infinity),
        (0x13, "nan", nan),
        (0x13, "neg", negative),
    ];
    assert_eq!(
        rows(&one(dir.path(), "special.bson", &elements)),
        vec![json!({"inf": "Infinity", "nan": "NaN", "neg": "-Infinity"})]
    );
}

#[test]
fn nested_documents_and_arrays_follow_the_json_nested_rules() {
    let dir = tempfile::tempdir().unwrap();
    let inner = bson_doc(&[(0x10, "k", 5i32.to_le_bytes().to_vec())]);
    let list = bson_doc(&[
        (0x10, "0", 1i32.to_le_bytes().to_vec()),
        (0x10, "1", 2i32.to_le_bytes().to_vec()),
    ]);
    let path = one(
        dir.path(),
        "nested.bson",
        &[(0x03, "obj", inner), (0x04, "list", list)],
    );
    assert_eq!(rows(&path), vec![json!({"obj": {"k": 5}, "list": [1, 2]})]);
}
