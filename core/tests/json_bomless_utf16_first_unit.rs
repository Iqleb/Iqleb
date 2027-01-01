use crate::common::{error_fields::tag, utf16::utf16 as encode, write_file};
use iqleb_core::{convert, ConvertOptions, IqlebError};
use std::path::Path;

fn utf16(text: &str, big_endian: bool) -> Vec<u8> {
    encode(text, false, !big_endian)
}

fn utf32(text: &str, big_endian: bool) -> Vec<u8> {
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

fn refusal(name: &str, bytes: Vec<u8>) -> IqlebError {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), name, bytes);
    let converted = fails(&input);
    let inspected = iqleb_core::inspect(&input, None).expect_err("inspect must refuse");
    assert_eq!(
        converted.to_string(),
        inspected.to_string().replace("inspect", "convert")
    );
    converted
}

fn fails(input: &Path) -> IqlebError {
    let output = input.with_extension("out.csv");
    convert(input, &output, &ConvertOptions::default(), |_| {})
        .expect_err("the input must be refused")
}

fn assert_names_bomless(err: &IqlebError, word: &str) {
    let message = err.to_string();
    assert_eq!(tag(err).as_deref(), Some("not-utf8"), "{message}");
    assert!(message.contains(word), "{message}");
    assert!(message.contains("with no byte order mark"), "{message}");
    assert!(!message.contains(".csv"), "{message}");
    for other in ["UTF-32LE", "UTF-32BE"] {
        assert!(word == other || !message.contains(other), "{message}");
    }
}

#[test]
fn bomless_utf16_json_and_jsonl_with_a_cjk_character_name_utf16() {
    let array = "[{\"a\":\"\u{4e00}\"}]";
    let lines = "{\"a\":\"\u{4e00}\"}\n";
    let cases = [
        ("u16le_cjk.json", utf16(array, false), "UTF-16LE"),
        ("u16be_cjk.json", utf16(array, true), "UTF-16BE"),
        ("u16le_cjk.jsonl", utf16(lines, false), "UTF-16LE"),
        ("u16be_cjk.jsonl", utf16(lines, true), "UTF-16BE"),
    ];
    for (name, bytes, word) in cases {
        assert_names_bomless(&refusal(name, bytes), word);
    }
}

#[test]
fn bomless_utf16_json_names_utf16_for_every_character_and_start() {
    for lead in ["[{", "{", "[", " [{", "\n{", "\t[{", "\r\n{"] {
        for text in ["\u{3000}", "\u{100}", "\u{2000}", "\u{1f600}", "x"] {
            let body = format!("{lead}\"a\":\"{text}\"}}");
            for (big_endian, word) in [(false, "UTF-16LE"), (true, "UTF-16BE")] {
                for name in ["start.json", "start.jsonl"] {
                    assert_names_bomless(&refusal(name, utf16(&body, big_endian)), word);
                }
            }
        }
    }
}

#[test]
fn bomless_utf32_and_ascii_utf16_json_keep_their_messages() {
    let array = "[{\"a\":\"x\"}]";
    let lines = "{\"a\":\"x\"}\n";
    let cases = [
        ("u16le.json", utf16(array, false), "UTF-16LE"),
        ("u16be.jsonl", utf16(lines, true), "UTF-16BE"),
        ("u32le.json", utf32(array, false), "UTF-32LE"),
        ("u32be.jsonl", utf32(lines, true), "UTF-32BE"),
    ];
    for (name, bytes, word) in cases {
        assert_names_bomless(&refusal(name, bytes), word);
    }
}

#[test]
fn utf8_json_with_a_raw_nul_after_the_first_character_keeps_its_result() {
    let cases: [(&str, &[u8]); 4] = [
        ("later.json", b"{\"a\":\"x\0y\"}"),
        ("later_array.json", b"[{\"a\":\"x\0y\"}]"),
        ("later.jsonl", b"{\"a\":\"x\0y\"}\n"),
        ("trailing.json", b"[{\"a\":1}]\0"),
    ];
    for (name, bytes) in cases {
        let err = refusal(name, bytes.to_vec());
        assert_ne!(tag(&err).as_deref(), Some("not-utf8"), "{err}");
    }
}

#[test]
fn utf8_json_that_starts_with_a_bracket_and_a_nul_keeps_its_result() {
    for (name, bytes) in [
        ("lead.json", b"[\0{\"a\":1}]".to_vec()),
        ("lead_brace.json", b"{\0\"a\":1}".to_vec()),
        ("lead.jsonl", b"{\0\"a\":1}\n".to_vec()),
        ("nul_first.json", b"\0[1\"".to_vec()),
        ("nul_bracket_nul.json", b"\0[\0\0".to_vec()),
    ] {
        let err = refusal(name, bytes);
        assert_ne!(tag(&err).as_deref(), Some("not-utf8"), "{err}");
    }
}

#[test]
fn bomless_utf16_text_that_does_not_start_like_json_keeps_its_result() {
    let le = refusal("text_le.json", utf16("ab\u{4e00}", false));
    assert_ne!(tag(&le).as_deref(), Some("not-utf8"), "{le}");
    let be = refusal("text_be.json", utf16("ab\u{4e00}", true));
    assert!(!be.to_string().contains("UTF-16BE"), "{be}");
}
