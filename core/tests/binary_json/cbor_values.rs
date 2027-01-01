use super::support::{cb_array, cb_head, cb_map, cb_text, column_types, rows, write};
use serde_json::json;

fn one(dir: &std::path::Path, name: &str, entries: &[(&str, Vec<u8>)]) -> std::path::PathBuf {
    write(dir, name, &cb_array(&[cb_map(entries)]))
}

#[test]
fn integers_of_every_width_are_read_exactly() {
    let dir = tempfile::tempdir().unwrap();
    let entries = [
        ("small", cb_head(0, 10)),
        ("u8", cb_head(0, 200)),
        ("u16", cb_head(0, 60_000)),
        ("u32", cb_head(0, 4_000_000_000)),
        (
            "u64",
            [vec![0x1b], 4_000_000_000_000u64.to_be_bytes().to_vec()].concat(),
        ),
        ("neg", cb_head(1, 99)),
        (
            "neg_min",
            [vec![0x3b], 0x7fff_ffff_ffff_ffffu64.to_be_bytes().to_vec()].concat(),
        ),
    ];
    assert_eq!(
        rows(&one(dir.path(), "ints.cbor", &entries)),
        vec![json!({
            "small": 10, "u8": 200, "u16": 60000, "u32": 4000000000u64,
            "u64": 4_000_000_000_000u64, "neg": -100, "neg_min": i64::MIN
        })]
    );
}

#[test]
fn integers_beyond_the_signed_range_are_kept_as_text() {
    let dir = tempfile::tempdir().unwrap();
    let entries = [
        (
            "big",
            [vec![0x1b], u64::MAX.to_be_bytes().to_vec()].concat(),
        ),
        (
            "small",
            [vec![0x3b], u64::MAX.to_be_bytes().to_vec()].concat(),
        ),
    ];
    assert_eq!(
        rows(&one(dir.path(), "wide.cbor", &entries)),
        vec![json!({"big": "18446744073709551615", "small": "-18446744073709551616"})]
    );
}

#[test]
fn floats_of_every_width_are_read() {
    let dir = tempfile::tempdir().unwrap();
    let entries = [
        ("half", vec![0xf9, 0x3e, 0x00]),
        (
            "single",
            [vec![0xfa], 1.5f32.to_be_bytes().to_vec()].concat(),
        ),
        (
            "double",
            [vec![0xfb], (-2.25f64).to_be_bytes().to_vec()].concat(),
        ),
    ];
    assert_eq!(
        rows(&one(dir.path(), "floats.cbor", &entries)),
        vec![json!({"half": 1.5, "single": 1.5, "double": -2.25})]
    );
}

#[test]
fn booleans_null_and_undefined_are_read() {
    let dir = tempfile::tempdir().unwrap();
    let entries = [
        ("t", vec![0xf5]),
        ("f", vec![0xf4]),
        ("n", vec![0xf6]),
        ("u", vec![0xf7]),
    ];
    assert_eq!(
        rows(&one(dir.path(), "simple.cbor", &entries)),
        vec![json!({"t": true, "f": false, "n": null, "u": null})]
    );
}

#[test]
fn byte_strings_stay_binary_columns() {
    let dir = tempfile::tempdir().unwrap();
    let entries = [("blob", [cb_head(2, 3), vec![1, 2, 3]].concat())];
    let path = one(dir.path(), "blob.cbor", &entries);
    assert_eq!(
        column_types(&path),
        vec![("blob".to_string(), "binary".to_string())]
    );
    assert_eq!(rows(&path), vec![json!({"blob": "base64:AQID"})]);
}

#[test]
fn epoch_timestamp_tag_becomes_a_timestamp_column() {
    let dir = tempfile::tempdir().unwrap();
    let entries = [
        ("whole", [cb_head(6, 1), cb_head(0, 1_700_000_000)].concat()),
        (
            "fractional",
            [
                cb_head(6, 1),
                vec![0xfb],
                1_700_000_000.5f64.to_be_bytes().to_vec(),
            ]
            .concat(),
        ),
        ("before", [cb_head(6, 1), cb_head(1, 0)].concat()),
    ];
    let path = one(dir.path(), "time.cbor", &entries);
    assert_eq!(
        column_types(&path),
        vec![
            ("whole".to_string(), "timestamp".to_string()),
            ("fractional".to_string(), "timestamp".to_string()),
            ("before".to_string(), "timestamp".to_string())
        ]
    );
    assert_eq!(
        rows(&path),
        vec![json!({
            "whole": "2023-11-14T22:13:20",
            "fractional": "2023-11-14T22:13:20.500",
            "before": "1969-12-31T23:59:59"
        })]
    );
}

#[test]
fn indefinite_length_strings_arrays_and_maps_are_read_within_the_record_bound() {
    let dir = tempfile::tempdir().unwrap();
    let chunked = [vec![0x7f], cb_text("ab"), cb_text("cd"), vec![0xff]].concat();
    let list = [vec![0x9f], cb_head(0, 1), cb_head(0, 2), vec![0xff]].concat();
    let map = [vec![0xbf], cb_text("k"), cb_head(0, 9), vec![0xff]].concat();
    let entries = [("text", chunked), ("list", list), ("map", map)];
    assert_eq!(
        rows(&one(dir.path(), "indefinite.cbor", &entries)),
        vec![json!({"text": "abcd", "list": [1, 2], "map": {"k": 9}})]
    );
}

#[test]
fn nested_values_follow_the_json_nested_rules() {
    let dir = tempfile::tempdir().unwrap();
    let entries = [
        ("list", cb_array(&[cb_head(0, 1), cb_head(0, 2)])),
        ("obj", cb_map(&[("k", cb_text("v"))])),
    ];
    assert_eq!(
        rows(&one(dir.path(), "nested.cbor", &entries)),
        vec![json!({"list": [1, 2], "obj": {"k": "v"}})]
    );
}

#[test]
fn date_time_text_tag_becomes_a_timestamp_column() {
    let dir = tempfile::tempdir().unwrap();
    let entries = [
        (
            "utc",
            [cb_head(6, 0), cb_text("2023-11-14T22:13:20.123456Z")].concat(),
        ),
        (
            "offset",
            [cb_head(6, 0), cb_text("2023-11-14T23:13:20+01:00")].concat(),
        ),
    ];
    let path = one(dir.path(), "date.cbor", &entries);
    assert_eq!(
        column_types(&path),
        vec![
            ("utc".to_string(), "timestamp".to_string()),
            ("offset".to_string(), "timestamp".to_string())
        ]
    );
    assert_eq!(
        rows(&path),
        vec![json!({"utc": "2023-11-14T22:13:20.123456", "offset": "2023-11-14T22:13:20"})]
    );
}

#[test]
fn cbor_wrapped_values_read_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let wrapped = [[0xd9, 0xd9, 0xf7].repeat(128), cb_head(0, 7)].concat();
    assert_eq!(
        rows(&one(dir.path(), "wrapped.cbor", &[("a", wrapped)])),
        vec![json!({"a": 7})]
    );
}
