use super::support::*;
use crate::common::write_file;
use iqleb_core::{convert, txt_looks_non_tabular, ConvertOptions, CsvOptions};

fn utf16le(text: &str) -> Vec<u8> {
    [vec![0xFF, 0xFE], utf16_bytes(text, false)].concat()
}

#[test]
fn both_utf32_byte_orders_are_named() {
    let dir = tempfile::tempdir().unwrap();
    let cases = [
        ("le32.csv", marked_utf32("a,b\n1,2\n", false), "UTF-32LE"),
        ("be32.csv", marked_utf32("a,b\n1,2\n", true), "UTF-32BE"),
    ];
    for (name, bytes, word) in cases {
        let input = write_file(dir.path(), name, bytes);
        assert_not_utf8(&fails_to_convert(&input), word);
    }
    let txt = write_file(
        dir.path(),
        "le32.txt",
        [0xFF, 0xFE, 0x00, 0x00, b'a', 0, 0, 0],
    );
    assert!(txt_looks_non_tabular(&txt, &CsvOptions::default()).is_err());
}

#[test]
fn utf16_and_windows_1252_json_and_jsonl_are_not_structural_or_io_errors() {
    let dir = tempfile::tempdir().unwrap();
    let json = "[{\"id\":1,\"name\":\"Zoë\"},{\"id\":2,\"name\":\"José\"}]";
    let jsonl = "{\"id\":1,\"name\":\"Zoë\"}\n{\"id\":2,\"name\":\"José\"}\n";
    let cases = [
        ("u16.json", utf16le(json), "UTF-16LE"),
        ("u16.jsonl", utf16le(jsonl), "UTF-16LE"),
        ("cp.json", cp1252_row(json), "UTF-8"),
        ("cp.jsonl", cp1252_row(jsonl), "UTF-8"),
    ];
    for (name, bytes, word) in cases {
        let input = write_file(dir.path(), name, bytes);
        let err = fails_to_convert(&input);
        assert_not_utf8(&err, word);
        let fields = err.fields();
        assert_ne!(
            field(&fields, "detailTag"),
            Some("json-top-level-not-array")
        );
        assert_ne!(err.kind(), "io", "{name}");
    }
}

#[test]
fn utf8_input_with_or_without_a_bom_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let bom = [0xEF, 0xBB, 0xBF];
    let cases: [(&str, &[u8], &[u8]); 3] = [
        ("a.csv", b"name,city\nZo\xC3\xAB,M\xC3\xBCnchen\n", &bom),
        ("a.json", b"[{\"name\":\"Zo\xC3\xAB\"}]", &bom),
        ("a.jsonl", b"{\"name\":\"Zo\xC3\xAB\"}\n", &bom),
    ];
    for (name, body, prefix) in cases {
        for (label, bytes) in [("plain", body.to_vec()), ("bom", [prefix, body].concat())] {
            let input = write_file(dir.path(), &format!("{label}_{name}"), bytes);
            let output = dir.path().join(format!("{label}_{name}.out.csv"));
            convert(&input, &output, &ConvertOptions::default(), |_| {})
                .unwrap_or_else(|e| panic!("{label} {name}: {e}"));
            let text = String::from_utf8_lossy(&std::fs::read(&output).unwrap()).into_owned();
            assert!(text.contains("Zoë"), "{label} {name}: {text}");
        }
    }
}

#[test]
fn json_jsonl_and_utf32_refusals_do_not_name_the_input_encoding_option() {
    let dir = tempfile::tempdir().unwrap();
    let cases = [
        ("cp.json", b"[{\"name\":\"Jos\xE9\"}]".to_vec()),
        ("cp.jsonl", b"{\"name\":\"Jos\xE9\"}\n".to_vec()),
        ("u32.csv", vec![0xFF, 0xFE, 0x00, 0x00, b'a', 0, 0, 0]),
    ];
    for (name, bytes) in cases {
        let input = write_file(dir.path(), name, bytes);
        let err = fails_to_convert(&input);
        let fields = err.fields();
        assert_eq!(field(&fields, "detailTag"), Some("not-utf8"), "{name}");
        assert!(!err.to_string().contains("input-encoding"), "{err}");
        assert!(
            err.to_string().contains("re-save the file as UTF-8"),
            "{err}"
        );
    }
}

fn utf16_bytes(text: &str, big_endian: bool) -> Vec<u8> {
    text.encode_utf16()
        .flat_map(|unit| {
            if big_endian {
                unit.to_be_bytes()
            } else {
                unit.to_le_bytes()
            }
        })
        .collect()
}

fn utf32_bytes(text: &str, big_endian: bool) -> Vec<u8> {
    text.chars()
        .flat_map(|c| {
            if big_endian {
                (c as u32).to_be_bytes()
            } else {
                (c as u32).to_le_bytes()
            }
        })
        .collect()
}

fn marked_utf32(text: &str, big_endian: bool) -> Vec<u8> {
    utf32_bytes(&format!("\u{feff}{text}"), big_endian)
}

#[test]
fn bomless_utf16_and_utf32_json_and_jsonl_name_the_encoding() {
    let record = "{\"a\":\"x\",\"b\":1}";
    let array = format!("[{record}]");
    let lines = format!("{record}\n");
    let cases = [
        ("u16le.jsonl", utf16_bytes(&lines, false), "UTF-16LE"),
        ("u16be.jsonl", utf16_bytes(&lines, true), "UTF-16BE"),
        ("u16le.json", utf16_bytes(&array, false), "UTF-16LE"),
        ("u16be.json", utf16_bytes(&array, true), "UTF-16BE"),
        ("u32le.jsonl", utf32_bytes(&lines, false), "UTF-32LE"),
        ("u32be.json", utf32_bytes(&array, true), "UTF-32BE"),
    ];
    for (name, bytes, word) in cases {
        let err = assert_refused_the_same_by_convert_and_inspect(name, bytes);
        assert_not_utf8(&err, word);
        let message = err.to_string();
        assert!(message.contains("with no byte order mark"), "{message}");
        assert!(!message.contains("input-encoding"), "{message}");
        assert_eq!(field(&err.fields(), "line"), Some("1"), "{name}");
    }
}

#[test]
fn a_utf32_byte_order_mark_in_json_is_not_reported_as_missing() {
    let record = "[{\"a\":1}]";
    for (name, bytes, word) in [
        ("le.json", marked_utf32(record, false), "UTF-32LE"),
        ("be.json", marked_utf32(record, true), "UTF-32BE"),
    ] {
        let err = assert_refused_the_same_by_convert_and_inspect(name, bytes);
        assert_not_utf8(&err, word);
        assert!(!err.to_string().contains("no byte order mark"), "{err}");
    }
}
