use super::support::{field, to_tsv, utf16_le};
use iqleb_core::InputEncoding;

const FIRST_READ: usize = 1024;

#[test]
fn a_bad_byte_after_a_character_split_between_reads_names_its_line() {
    let mut bytes = b"a,b\n1,2\n3,".to_vec();
    bytes.resize(FIRST_READ - 1, b'x');
    bytes.extend("é\n4,".as_bytes());
    bytes.extend(b"\xE9\n");
    let error = to_tsv("split.csv", bytes, None).unwrap_err();
    assert_eq!(field(&error, "line").as_deref(), Some("4"), "{error}");
}

#[test]
fn an_incomplete_gbk_character_names_its_own_line_and_offset() {
    let error = to_tsv(
        "bad.csv",
        b"a,b\n1,\x81\x30\x41\n",
        Some(InputEncoding::Gbk),
    )
    .unwrap_err();
    assert_eq!(field(&error, "line").as_deref(), Some("2"), "{error}");
    assert_eq!(field(&error, "offset").as_deref(), Some("6"), "{error}");
    assert_eq!(field(&error, "byte").as_deref(), Some("0x81"), "{error}");
}

#[test]
fn a_surrogate_pair_split_between_reads_is_decoded() {
    let text = format!("{}😀\n1\n", "a".repeat(FIRST_READ / 2 - 1));
    assert_eq!(
        to_tsv("pair.txt", utf16_le(&text), Some(InputEncoding::Utf16Le)).unwrap(),
        text
    );
}

#[test]
fn a_high_surrogate_before_a_character_above_the_surrogates_is_refused() {
    let mut bytes = utf16_le("a,b\n1,");
    bytes.extend([0x00, 0xD8]);
    bytes.extend(utf16_le("！\n"));
    let error = to_tsv("lone.csv", bytes, Some(InputEncoding::Utf16Le)).unwrap_err();
    assert_eq!(
        field(&error, "detailTag").as_deref(),
        Some("invalid-encoded-text"),
        "{error}"
    );
    assert_eq!(field(&error, "offset").as_deref(), Some("12"), "{error}");
}

#[test]
fn a_nul_in_declared_windows_1252_text_is_kept() {
    assert_eq!(
        to_tsv(
            "nul.csv",
            b"id,note\n1,a\0\xE9\n",
            Some(InputEncoding::Windows1252)
        )
        .unwrap(),
        "id\tnote\n1\ta\0é\n"
    );
}
