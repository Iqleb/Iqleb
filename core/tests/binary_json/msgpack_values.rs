use super::support::{column_types, mp_array, mp_map, mp_str, rows, write};
use serde_json::json;

fn one(dir: &std::path::Path, name: &str, entries: &[(&str, Vec<u8>)]) -> std::path::PathBuf {
    write(dir, name, &mp_array(&[mp_map(entries)]))
}

#[test]
fn integers_of_every_width_are_read_exactly() {
    let dir = tempfile::tempdir().unwrap();
    let entries = [
        ("fix", vec![0x7f]),
        ("neg_fix", vec![0xff]),
        ("u8", vec![0xcc, 0xfe]),
        ("u16", vec![0xcd, 0xff, 0xfe]),
        ("u32", vec![0xce, 0xff, 0xff, 0xff, 0xfe]),
        (
            "u64_small",
            [vec![0xcf], 4_000_000_000_000u64.to_be_bytes().to_vec()].concat(),
        ),
        ("i8", vec![0xd0, 0x80]),
        ("i16", vec![0xd1, 0x80, 0x00]),
        ("i32", vec![0xd2, 0x80, 0x00, 0x00, 0x00]),
        (
            "i64",
            [vec![0xd3], i64::MIN.to_be_bytes().to_vec()].concat(),
        ),
    ];
    let all = rows(&one(dir.path(), "ints.msgpack", &entries));
    assert_eq!(
        all,
        vec![json!({
            "fix": 127, "neg_fix": -1, "u8": 254, "u16": 65534, "u32": 4294967294u64,
            "u64_small": 4_000_000_000_000u64, "i8": -128, "i16": -32768,
            "i32": i32::MIN, "i64": i64::MIN
        })]
    );
}

#[test]
fn an_unsigned_integer_beyond_the_signed_range_is_kept_as_text() {
    let dir = tempfile::tempdir().unwrap();
    let entries = [(
        "big",
        [vec![0xcf], u64::MAX.to_be_bytes().to_vec()].concat(),
    )];
    let path = one(dir.path(), "big.msgpack", &entries);
    assert_eq!(rows(&path), vec![json!({"big": "18446744073709551615"})]);
    assert_eq!(
        column_types(&path),
        vec![("big".to_string(), "string".to_string())]
    );
}

#[test]
fn floats_of_both_widths_are_read() {
    let dir = tempfile::tempdir().unwrap();
    let entries = [
        (
            "single",
            [vec![0xca], 1.5f32.to_be_bytes().to_vec()].concat(),
        ),
        (
            "double",
            [vec![0xcb], (-2.25f64).to_be_bytes().to_vec()].concat(),
        ),
    ];
    assert_eq!(
        rows(&one(dir.path(), "floats.msgpack", &entries)),
        vec![json!({"single": 1.5, "double": -2.25})]
    );
}

#[test]
fn strings_booleans_and_null_are_read() {
    let dir = tempfile::tempdir().unwrap();
    let long = "x".repeat(40);
    let entries = [
        ("s", mp_str("héllo")),
        ("long", mp_str(&long)),
        ("t", vec![0xc3]),
        ("f", vec![0xc2]),
        ("n", vec![0xc0]),
    ];
    assert_eq!(
        rows(&one(dir.path(), "scalars.msgpack", &entries)),
        vec![json!({"s": "héllo", "long": long, "t": true, "f": false, "n": null})]
    );
}

#[test]
fn binary_values_stay_binary_columns() {
    let dir = tempfile::tempdir().unwrap();
    let entries = [
        ("blob", vec![0xc4, 3, 1, 2, 3]),
        ("wide", [vec![0xc5, 0, 2], vec![9, 8]].concat()),
    ];
    let path = one(dir.path(), "blob.msgpack", &entries);
    assert_eq!(
        column_types(&path),
        vec![
            ("blob".to_string(), "binary".to_string()),
            ("wide".to_string(), "binary".to_string())
        ]
    );
    assert_eq!(
        rows(&path),
        vec![json!({"blob": "base64:AQID", "wide": "base64:CQg="})]
    );
}

#[test]
fn timestamp_extensions_of_every_size_become_timestamp_columns() {
    let dir = tempfile::tempdir().unwrap();
    let seconds_32 = [vec![0xd6, 0xff], 1_700_000_000u32.to_be_bytes().to_vec()].concat();
    let packed = (500_000_000u64 << 34) | 1_700_000_000;
    let seconds_64 = [vec![0xd7, 0xff], packed.to_be_bytes().to_vec()].concat();
    let before_epoch = [
        vec![0xc7, 12, 0xff],
        999_999_000u32.to_be_bytes().to_vec(),
        (-1i64).to_be_bytes().to_vec(),
    ]
    .concat();
    let entries = [("a", seconds_32), ("b", seconds_64), ("c", before_epoch)];
    let path = one(dir.path(), "time.msgpack", &entries);
    assert_eq!(
        column_types(&path),
        vec![
            ("a".to_string(), "timestamp".to_string()),
            ("b".to_string(), "timestamp".to_string()),
            ("c".to_string(), "timestamp".to_string())
        ]
    );
    assert_eq!(
        rows(&path),
        vec![json!({
            "a": "2023-11-14T22:13:20",
            "b": "2023-11-14T22:13:20.500",
            "c": "1969-12-31T23:59:59.999999"
        })]
    );
}

#[test]
fn nested_values_follow_the_json_nested_rules() {
    let dir = tempfile::tempdir().unwrap();
    let entries = [
        ("list", mp_array(&[vec![1], vec![2], vec![3]])),
        ("obj", mp_map(&[("k", mp_str("v")), ("n", vec![7])])),
    ];
    assert_eq!(
        rows(&one(dir.path(), "nested.msgpack", &entries)),
        vec![json!({"list": [1, 2, 3], "obj": {"k": "v", "n": 7}})]
    );
}

#[test]
fn binary_and_timestamp_inside_a_nested_value_become_text() {
    let dir = tempfile::tempdir().unwrap();
    let stamp = [vec![0xd6, 0xff], 1_700_000_000u32.to_be_bytes().to_vec()].concat();
    let entries = [(
        "obj",
        mp_map(&[("blob", vec![0xc4, 1, 255]), ("when", stamp)]),
    )];
    assert_eq!(
        rows(&one(dir.path(), "inner.msgpack", &entries)),
        vec![json!({"obj": {"blob": "base64:/w==", "when": "2023-11-14T22:13:20"}})]
    );
}

#[test]
fn a_column_mixing_binary_and_text_becomes_text() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = mp_array(&[
        mp_map(&[("v", vec![0xc4, 1, 255])]),
        mp_map(&[("v", mp_str("plain"))]),
    ]);
    let path = write(dir.path(), "mixed.msgpack", &bytes);
    assert_eq!(
        rows(&path),
        vec![json!({"v": "base64:/w=="}), json!({"v": "plain"})]
    );
}
