use super::support::*;

#[test]
fn a_byte_that_is_not_utf8_in_a_top_level_member_key_is_refused_like_any_other() {
    let cases: [(&str, &[u8], &str, &str); 10] = [
        (
            "key_top.json",
            b"{\"no\xe9te\":1,\"data\":[{\"a\":1}]}",
            "0xE9",
            "1",
        ),
        (
            "key_start.json",
            b"{\"\xe9a\":1,\"data\":[{\"a\":1}]}",
            "0xE9",
            "1",
        ),
        (
            "key_end.json",
            b"{\"note\xe9\":1,\"data\":[{\"a\":1}]}",
            "0xE9",
            "1",
        ),
        (
            "key_line.json",
            b"{\n\"x\":1,\n  \"no\xe9te\":1,\"data\":[{\"a\":1}]}",
            "0xE9",
            "3",
        ),
        (
            "key_after_data.json",
            b"{\"data\":[{\"a\":1}],\"no\xe9te\":1}",
            "0xE9",
            "1",
        ),
        (
            "key_truncated_sequence.json",
            b"{\"no\xe2\x82\":1,\"data\":[{\"a\":1}]}",
            "0xE2",
            "1",
        ),
        ("key_no_wrapper.json", b"{\"a\xe9\":1}", "0xE9", "1"),
        (
            "key_after_escape.json",
            b"{\"n\\u00e9\xe9\":1,\"data\":[{\"a\":1}]}",
            "0xE9",
            "1",
        ),
        (
            "key_newline_before_byte.json",
            b"{\"x\":1,\n\"a\nb\xe9\":1,\"data\":[{\"a\":1}]}",
            "0xE9",
            "3",
        ),
        (
            "key_second_member.json",
            b"{\"x\":1,\"y\":2,\"no\xffte\":3,\"data\":[{\"a\":1}]}",
            "0xFF",
            "1",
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
fn valid_multibyte_top_level_keys_still_convert() {
    let keys = [
        "\u{e9}",
        "\u{4e2d}",
        "\u{1f600}",
        "\\u0000\\ud83d\\ude00",
        "n\\u00e9",
    ];
    for key in keys {
        let text = format!("{{\"{key}\":1,\"data\":[{{\"a\":1}}],\"{key}2\":[2]}}");
        assert_eq!(
            convert_text("keys.json", text.into_bytes()),
            "a\n1\n",
            "{key}"
        );
    }
}

#[test]
fn a_malformed_top_level_key_keeps_the_json_wording() {
    let cases: [(&str, &[u8], &str); 5] = [
        (
            "unquoted.json",
            b"{note:1,\"data\":[{\"a\":1}]}",
            "expected a string key in the object",
        ),
        (
            "number.json",
            b"{1:2,\"data\":[{\"a\":1}]}",
            "expected a string key in the object",
        ),
        (
            "no_colon.json",
            b"{\"note\" 1,\"data\":[{\"a\":1}]}",
            "expected ':' after an object key",
        ),
        (
            "unterminated.json",
            b"{\"note:1,\"data\":[{\"a\":1}]}",
            "expected ':' after an object key",
        ),
        (
            "bad_escape.json",
            b"{\"a\\q\":1,\"data\":[{\"a\":1}]}",
            "invalid object key",
        ),
    ];
    for (name, bytes, wording) in cases {
        let err = assert_refused_the_same_by_convert_and_inspect(name, bytes.to_vec());
        let message = err.to_string();
        assert!(message.contains(wording), "{name}: {message}");
        assert_ne!(
            field(&err.fields(), "detailTag"),
            Some("not-utf8"),
            "{name}"
        );
    }
}
