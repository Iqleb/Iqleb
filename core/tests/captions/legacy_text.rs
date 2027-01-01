use iqleb_core::subtitle::read_captions;
use iqleb_core::LegacyText;

use super::support::fixture;

fn bytes(name: &str) -> Vec<u8> {
    std::fs::read(fixture(&format!("encodings/{name}"))).unwrap()
}

#[test]
fn arabic_and_hebrew_pages_classify_as_non_latin() {
    for name in [
        "arabic-windows-1256.srt",
        "arabic-iso-8859-6.srt",
        "hebrew-windows-1255.srt",
    ] {
        assert_eq!(LegacyText::of(&bytes(name)), LegacyText::NonLatin, "{name}");
    }
}

const RUSSIAN_1251: &[u8] =
    b"1\n00:00:01,000 --> 00:00:02,000\n\xCF\xF0\xE8\xE2\xE5\xF2, \xEC\xE8\xF0!\n";
const GREEK_1253: &[u8] =
    b"1\n00:00:01,000 --> 00:00:02,000\n\xC3\xE5\xE9\xDC \xF3\xEF\xF5 \xEA\xFC\xF3\xEC\xE5\n";

#[test]
fn cyrillic_and_greek_pages_classify_as_non_latin() {
    assert_eq!(LegacyText::of(RUSSIAN_1251), LegacyText::NonLatin);
    assert_eq!(LegacyText::of(GREEK_1253), LegacyText::NonLatin);
}

#[test]
fn a_russian_refusal_offers_windows_1251_and_does_not_call_it_arabic_only() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("russian.srt");
    std::fs::write(&path, RUSSIAN_1251).unwrap();
    let message = read_captions(&path, "SRT captions", None)
        .unwrap_err()
        .to_string();
    assert!(message.contains("windows-1251"), "{message}");
    assert!(message.contains("Cyrillic"), "{message}");
    assert!(message.contains("does not guess"), "{message}");
}

#[test]
fn gbk_classifies_as_double_byte() {
    assert_eq!(
        LegacyText::of(&bytes("chinese-gbk.srt")),
        LegacyText::DoubleByte
    );
}

#[test]
fn western_and_ascii_bytes_stay_unknown() {
    assert_eq!(
        LegacyText::of(&bytes("western-windows-1252.srt")),
        LegacyText::Unknown
    );
    assert_eq!(LegacyText::of(b"plain ascii"), LegacyText::Unknown);
    assert_eq!(LegacyText::of(b""), LegacyText::Unknown);
}

#[test]
fn a_lone_high_byte_or_two_accents_stay_unknown() {
    assert_eq!(LegacyText::of(b"Zo\xEB,"), LegacyText::Unknown);
    assert_eq!(LegacyText::of(b"a \xE9\xE0 b \xE9"), LegacyText::Unknown);
}

#[test]
fn the_refusal_message_depends_only_on_the_bytes() {
    let message = |name: &str| {
        read_captions(&fixture(&format!("encodings/{name}")), "SRT captions", None)
            .unwrap_err()
            .to_string()
    };
    assert!(message("arabic-windows-1256.srt").contains("does not guess"));
    assert!(message("hebrew-windows-1255.srt").contains("windows-1255"));
    assert!(message("chinese-gbk.srt").contains("double-byte"));
    assert!(!message("western-windows-1252.srt").contains("does not guess"));
}

#[test]
fn a_russian_text_of_only_even_length_words_is_classed_double_byte() {
    assert_eq!(
        LegacyText::of(b"\xCF\xF0\xE8\xE2\xE5\xF2, \xCF\xEE\xEA\xE0"),
        LegacyText::DoubleByte
    );
}
