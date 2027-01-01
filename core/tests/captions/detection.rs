use std::path::{Path, PathBuf};

use iqleb_core::subtitle::read_captions;
use iqleb_core::{CodePage, InputEncoding, IqlebError};

use super::support::fixture;

fn encoded(name: &str) -> PathBuf {
    fixture(&format!("encodings/{name}"))
}

fn expected(name: &str) -> String {
    std::fs::read_to_string(encoded(name)).unwrap()
}

fn read(path: &Path, declared: Option<InputEncoding>) -> Result<String, IqlebError> {
    read_captions(path, "SRT captions", declared).map(|read| read.text)
}

const LEGACY: [(&str, &str, CodePage); 3] = [
    ("arabic", "windows-1256", CodePage::Windows1256),
    ("arabic", "iso-8859-6", CodePage::Iso8859_6),
    ("hebrew", "windows-1255", CodePage::Windows1255),
];

#[test]
fn the_utf8_originals_are_read_as_utf8_without_an_option() {
    for language in ["arabic", "hebrew", "western", "chinese"] {
        let path = encoded(&format!("{language}.srt"));
        let read = read_captions(&path, "SRT captions", None).unwrap();
        assert_eq!(read.encoding, InputEncoding::Utf8, "{language}");
        assert_eq!(
            read.text.as_bytes(),
            std::fs::read(&path).unwrap(),
            "{language}"
        );
    }
}

#[test]
fn legacy_files_are_never_guessed_and_the_refusal_names_the_option() {
    for name in [
        "arabic-windows-1256",
        "arabic-iso-8859-6",
        "hebrew-windows-1255",
        "western-windows-1252",
        "chinese-gbk",
    ] {
        let error = read(&encoded(&format!("{name}.srt")), None).unwrap_err();
        assert!(
            matches!(error, IqlebError::InvalidData { .. }),
            "{name}: {error:?}"
        );
        let message = error.to_string();
        assert!(message.contains("--input-encoding"), "{name}: {message}");
        assert!(message.contains("line 3"), "{name}: {message}");
    }
}

#[test]
fn a_declared_code_page_decodes_each_legacy_fixture_to_its_utf8_original() {
    for (language, name, page) in LEGACY {
        let declared = Some(InputEncoding::CodePage(page));
        let path = encoded(&format!("{language}-{name}.srt"));
        assert_eq!(
            read(&path, declared).unwrap(),
            expected(&format!("{language}.srt")),
            "{name}"
        );
    }
}

#[test]
fn utf8_text_that_is_also_valid_in_a_legacy_page_is_not_reinterpreted() {
    let path = encoded("arabic.srt");
    let read = read_captions(&path, "SRT captions", None).unwrap();
    assert_eq!(read.text, expected("arabic.srt"));
    let wrong = read_captions(
        &path,
        "SRT captions",
        Some(InputEncoding::CodePage(CodePage::Windows1256)),
    )
    .unwrap();
    assert_ne!(wrong.text, read.text);
    assert!(wrong.text.contains("ظ"), "{}", wrong.text);
}

#[test]
fn a_cp1252_pair_that_is_valid_utf8_is_read_as_utf8_and_that_is_documented_behaviour() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pair.srt");
    let bytes = b"1\n00:00:01,000 --> 00:00:02,000\nCaf\xC3\xA9\n";
    std::fs::write(&path, bytes).unwrap();
    assert_eq!(read(&path, None).unwrap().lines().last(), Some("Café"));
}

#[test]
fn a_byte_order_mark_that_contradicts_the_declared_encoding_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let body = "1\n00:00:01,000 --> 00:00:02,000\nA\n";
    let mut utf8 = vec![0xEF, 0xBB, 0xBF];
    utf8.extend_from_slice(body.as_bytes());
    let mut utf16 = vec![0xFF, 0xFE];
    utf16.extend(body.encode_utf16().flat_map(u16::to_le_bytes));
    for (name, bytes) in [("utf8.srt", utf8), ("utf16.srt", utf16)] {
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        let declared = Some(InputEncoding::CodePage(CodePage::Windows1256));
        assert!(read(&path, declared).is_err(), "{name}");
    }
}

#[test]
fn bytes_a_declared_page_leaves_undefined_are_refused_not_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("undefined.srt");
    let mut bytes = b"1\n00:00:01,000 --> 00:00:02,000\n".to_vec();
    bytes.extend_from_slice(&[0xD9, 0xFF, b'\n']);
    std::fs::write(&path, &bytes).unwrap();
    let declared = Some(InputEncoding::CodePage(CodePage::Windows1255));
    let error = read(&path, declared).unwrap_err();
    assert!(matches!(error, IqlebError::InvalidData { .. }), "{error:?}");
}

#[test]
fn truncated_and_lone_surrogate_utf16_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    for (name, bytes) in [
        ("odd.srt", vec![0xFF, 0xFE, b'1']),
        ("lone.srt", vec![0xFF, 0xFE, 0x00, 0xD8, 0x41, 0x00]),
        ("lone-be.srt", vec![0xFE, 0xFF, 0xD8, 0x00, 0x00, 0x41]),
    ] {
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        assert!(read(&path, None).is_err(), "{name}");
    }
}
