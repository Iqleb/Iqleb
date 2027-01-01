use super::support::*;
use crate::common::write_file;
use iqleb_core::{convert, ConvertOptions};

#[test]
fn a_json_byte_that_is_not_utf8_outside_a_string_names_the_encoding_and_line() {
    let cases: [(&str, &[u8], &str); 5] = [
        ("after_comma.json", b"[{\"a\":1},\xff{\"a\":2}]", "1"),
        ("after_value.json", b"[{\"a\":1}\xff,{\"a\":2}]", "1"),
        (
            "later_line.json",
            b"[{\"a\":1},\n{\"a\":2},\n\xff{\"a\":3}]",
            "3",
        ),
        ("in_object.json", b"[{\"a\":\xff1}]", "1"),
        ("wrapped.json", b"{\"rows\":[{\"a\":1},\xff{\"a\":2}]}", "1"),
    ];
    for (name, bytes, line) in cases {
        let err = assert_refused_the_same_by_convert_and_inspect(name, bytes.to_vec());
        assert_not_utf8(&err, "UTF-8");
        let fields = err.fields();
        assert_eq!(field(&fields, "byte"), Some("0xFF"), "{name}");
        assert_eq!(field(&fields, "line"), Some(line), "{name}");
    }
}

#[test]
fn nul_bytes_in_an_otherwise_utf8_json_file_keep_their_result() {
    let dir = tempfile::tempdir().unwrap();
    let escaped = write_file(dir.path(), "escaped.json", b"[{\"a\":\"\\u0000\"}]");
    let output = escaped.with_extension("out.csv");
    convert(&escaped, &output, &ConvertOptions::default(), |_| {}).expect("escaped NUL converts");
    for (name, bytes) in [
        ("trailing.json", b"[{\"a\":1}]\0".to_vec()),
        ("raw_in_string.json", b"[{\"a\":\"x\0y\"}]".to_vec()),
        ("trailing.jsonl", b"{\"a\":1}\n\0".to_vec()),
    ] {
        let input = write_file(dir.path(), name, bytes);
        let err = fails_to_convert(&input);
        let fields = err.fields();
        assert_ne!(field(&fields, "detailTag"), Some("not-utf8"), "{err}");
    }
}

#[test]
fn a_json_byte_that_is_not_utf8_is_refused_wherever_it_sits() {
    let cases: [(&str, &[u8], &str, &str); 7] = [
        (
            "skipped_member.json",
            b"{\"data\":[{\"a\":1},{\"a\":2}],\"note\":\"caf\xe9\"}",
            "0xE9",
            "1",
        ),
        (
            "skipped_array.json",
            b"{\"data\":[{\"a\":1},{\"a\":2}],\"tags\":[\"ok\",\"\xff\xfe\"]}",
            "0xFF",
            "1",
        ),
        (
            "smaller_array.json",
            b"{\"data\":[{\"a\":1},{\"a\":2}],\"other\":[{\"b\":\"\xe9\"}]}",
            "0xE9",
            "1",
        ),
        (
            "skipped_before.json",
            b"{\"note\":{\"x\":[1,\n\"caf\xe9\"]},\"data\":[{\"a\":1},{\"a\":2}]}",
            "0xE9",
            "2",
        ),
        (
            "after_root.json",
            b"[{\"a\":1},{\"a\":2}]\xe2\x82",
            "0xE2",
            "1",
        ),
        (
            "after_root_line.json",
            b"[{\"a\":1},{\"a\":2}]\n\n\xe2",
            "0xE2",
            "3",
        ),
        (
            "after_wrapper.json",
            b"{\"data\":[{\"a\":1}]}\n\xf0\x9f\x98",
            "0xF0",
            "2",
        ),
    ];
    for (name, bytes, byte, line) in cases {
        let err = assert_refused_the_same_by_convert_and_inspect(name, bytes.to_vec());
        assert_not_utf8(&err, "UTF-8");
        let fields = err.fields();
        assert_eq!(field(&fields, "byte"), Some(byte), "{name}");
        assert_eq!(field(&fields, "line"), Some(line), "{name}");
    }
}

#[test]
fn a_bad_byte_straddling_the_read_buffer_in_a_skipped_member_is_refused() {
    for offset in boundary_offsets() {
        for lead in [&b"\xe2\x82"[..], &b"\xf0\x9f\x98"[..], &b"\xc3"[..]] {
            let mut bytes = b"{\n\n\n\"note\":\"".to_vec();
            bytes.resize(offset - lead.len(), b'a');
            bytes.extend(lead);
            bytes.extend(b"z\",\"data\":[{\"a\":1}]}");
            let err = assert_refused_the_same_by_convert_and_inspect("straddle.json", bytes);
            let fields = err.fields();
            assert_not_utf8(&err, "UTF-8");
            assert_eq!(field(&fields, "line"), Some("4"), "{offset}");
            assert_eq!(field(&fields, "byte"), Some(&*format!("0x{:02X}", lead[0])));
        }
    }
}

fn boundary_offsets() -> Vec<usize> {
    let mut offsets = vec![8 * 1024];
    offsets.extend((12..=20).map(|power| 1usize << power));
    offsets
}

#[test]
fn multibyte_text_in_skipped_parts_converts_across_every_buffer_boundary() {
    const DATA: &str = "\"data\":[{\"a\":1},{\"a\":2}]";
    let shapes = [
        ("{\"note\":\"".to_string(), format!("\",{DATA}}}")),
        (format!("{{{DATA},\"note\":\""), "\"}".to_string()),
        ("{\"tags\":[\"".to_string(), format!("\"],{DATA}}}")),
        (format!("{{{DATA},\"tags\":[\""), "\"]}".to_string()),
        ("{\"o\":[{\"b\":\"".to_string(), format!("\"}}],{DATA}}}")),
    ];
    for offset in boundary_offsets() {
        for character in ["\u{e9}", "\u{65e5}", "\u{1f600}"] {
            for shift in 1..character.len() {
                for (prefix, suffix) in &shapes {
                    let pad = "x".repeat(offset - prefix.len() - shift);
                    let text = format!("{prefix}{pad}{character}{character}{suffix}");
                    let output = convert_text("straddle.json", text.into_bytes());
                    assert_eq!(output, "a\n1\n2\n", "{offset} {character} {shift} {prefix}");
                }
            }
        }
    }
}

#[test]
fn valid_multibyte_text_after_the_root_value_is_refused_as_damaged_not_as_non_utf8() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "after.json", "[{\"a\":1}] \u{65e5}".as_bytes());
    let err = fails_to_convert(&input);
    let message = err.to_string();
    assert!(
        message.contains("the JSON is damaged or not valid at line"),
        "{message}"
    );
    assert_ne!(
        field(&err.fields(), "detailTag"),
        Some("not-utf8"),
        "{message}"
    );
}

#[test]
fn a_skipped_member_over_the_record_limit_keeps_its_refusal() {
    let mut bytes = b"{\"note\":\"".to_vec();
    bytes.resize(bytes.len() + 17 * 1024 * 1024, b'a');
    bytes.extend(b"\xe9\",\"data\":[{\"a\":1}]}");
    let err = assert_refused_the_same_by_convert_and_inspect("huge.json", bytes);
    assert!(err.to_string().contains("safety limit"), "{err}");
}

#[test]
fn the_first_bad_byte_in_file_order_wins_over_a_later_defect() {
    let key_first = b"{\"no\xe9te\":1,\"data\":[{\"a\":}]}";
    let err = assert_refused_the_same_by_convert_and_inspect("key_first.json", key_first.to_vec());
    assert_not_utf8(&err, "UTF-8");
    let escape_first = b"{\"n\\q\xe9\":1,\"data\":[{\"a\":1}]}";
    let err =
        assert_refused_the_same_by_convert_and_inspect("escape_first.json", escape_first.to_vec());
    assert_not_utf8(&err, "UTF-8");
    let key_second = b"{\"data\":[{\"a\":}],\"no\xe9te\":1}";
    let err =
        assert_refused_the_same_by_convert_and_inspect("key_second.json", key_second.to_vec());
    assert_ne!(field(&err.fields(), "detailTag"), Some("not-utf8"), "{err}");
}
