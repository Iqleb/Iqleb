use super::support::{field, to_tsv, utf16_le};
use iqleb_core::InputEncoding;

#[test]
fn utf16_text_in_two_indic_scripts_converts_when_declared() {
    let text = "रामनाम\tਰਾਮਨਾਮ\nसीता\tਸੀਤਾ\n";
    assert_eq!(
        to_tsv("indic.txt", utf16_le(text), Some(InputEncoding::Utf16Le)).unwrap(),
        text
    );
}

#[test]
fn utf16_text_of_mostly_ascii_looking_bytes_converts_when_declared() {
    let text = "東京都山田村本\n";
    assert_eq!(
        to_tsv("kanji.txt", utf16_le(text), Some(InputEncoding::Utf16Le)).unwrap(),
        text
    );
}

#[test]
fn one_nul_in_a_very_short_file_is_not_taken_for_utf16() {
    assert_eq!(to_tsv("short.csv", b"a\0b\n", None).unwrap(), "a\0b\n");
}

#[test]
fn a_few_stray_nuls_in_json_are_not_taken_for_utf32() {
    let text = b"[{\"note\":\"aaa\0aaaa\0aaaa\0aaaa\"}]";
    assert_eq!(
        text.iter()
            .enumerate()
            .filter(|(_, &byte)| byte == 0)
            .map(|(at, _)| at % 4)
            .collect::<Vec<_>>(),
        [1, 2, 3]
    );
    let message = to_tsv("nuls.json", text, None).unwrap_err().to_string();
    assert!(!message.contains("UTF-32"), "{message}");
}

#[test]
fn double_byte_text_cut_inside_a_character_by_the_sample_is_still_named() {
    let mut bytes = b"\xC4\xE3,".to_vec();
    bytes.resize(64 * 1024 - 1, b'a');
    bytes.extend(b"\xC4\xE3\n1,2\n");
    let error = to_tsv("gbk.csv", bytes, None).unwrap_err();
    assert_eq!(
        field(&error, "legacy").as_deref(),
        Some("double-byte"),
        "{error}"
    );
}
