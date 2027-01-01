use iqleb_core::subtitle::{parse_srt, parse_vtt, read_captions, write_srt, write_vtt};
use iqleb_core::{CodePage, InputEncoding, IqlebError};

use super::support::{fixture, fixture_text};

#[test]
fn a_windows_1256_file_read_with_its_encoding_matches_the_utf8_original() {
    let read = read_captions(
        &fixture("arabic-windows-1256.srt"),
        "SRT captions",
        Some(InputEncoding::CodePage(CodePage::Windows1256)),
    )
    .unwrap();
    assert_eq!(read.text, fixture_text("arabic.srt"));
    assert_eq!(
        read.encoding,
        InputEncoding::CodePage(CodePage::Windows1256)
    );
    assert!(!read.byte_order_mark);
}

#[test]
fn utf8_with_a_bom_and_utf16_with_a_bom_are_recognised_without_an_option() {
    let dir = tempfile::tempdir().unwrap();
    let text = fixture_text("hebrew.srt");
    let mut utf8 = vec![0xEF, 0xBB, 0xBF];
    utf8.extend_from_slice(text.as_bytes());
    let mut le = vec![0xFF, 0xFE];
    le.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    let mut be = vec![0xFE, 0xFF];
    be.extend(text.encode_utf16().flat_map(u16::to_be_bytes));
    for (name, bytes, encoding) in [
        ("utf8.srt", utf8, InputEncoding::Utf8),
        ("le.srt", le, InputEncoding::Utf16Le),
        ("be.srt", be, InputEncoding::Utf16Be),
    ] {
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        let read = read_captions(&path, "SRT captions", None).unwrap();
        assert_eq!(read.text, text, "{name}");
        assert_eq!(read.encoding, encoding, "{name}");
        assert!(read.byte_order_mark, "{name}");
    }
}

#[test]
fn iso_8859_6_decodes_arabic_letters_and_refuses_unassigned_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("iso.srt");
    let mut bytes = b"1\n00:00:01,000 --> 00:00:02,000\n".to_vec();
    bytes.extend_from_slice(&[0xE5, 0xD1, 0xCD, 0xC8, 0xC7, 0xAC, b'\n']);
    std::fs::write(&path, &bytes).unwrap();
    let encoding = Some(InputEncoding::CodePage(CodePage::Iso8859_6));
    let read = read_captions(&path, "SRT captions", encoding).unwrap();
    assert!(read.text.ends_with("مرحبا،\n"), "{}", read.text);
    assert_eq!(CodePage::parse("ISO-8859-6"), Some(CodePage::Iso8859_6));
    assert_eq!(CodePage::Iso8859_6.to_string(), "ISO-8859-6");
    bytes.push(0xA1);
    std::fs::write(&path, &bytes).unwrap();
    assert!(read_captions(&path, "SRT captions", encoding).is_err());
}

#[test]
fn hebrew_and_arabic_fixtures_survive_srt_to_webvtt_to_srt_byte_for_byte() {
    for name in ["arabic.srt", "hebrew.srt"] {
        let srt = fixture_text(name);
        let vtt = write_vtt(&parse_srt(&srt).unwrap()).unwrap();
        assert_eq!(write_srt(&parse_vtt(&vtt).unwrap()).unwrap(), srt, "{name}");
    }
}

#[test]
fn gbk_and_big5_files_read_with_their_encoding_match_the_utf8_originals() {
    for (name, original, encoding) in [
        ("chinese-gbk.lrc", "chinese.lrc", InputEncoding::Gbk),
        ("chinese-big5.lrc", "chinese-trad.lrc", InputEncoding::Big5),
    ] {
        let read = read_captions(&fixture(name), "LRC captions", Some(encoding)).unwrap();
        assert_eq!(read.text, fixture_text(original), "{name}");
        assert_eq!(read.encoding, encoding, "{name}");
        assert!(!read.byte_order_mark, "{name}");
    }
    assert_eq!(InputEncoding::parse("GBK"), Some(InputEncoding::Gbk));
    assert_eq!(InputEncoding::parse("big5"), Some(InputEncoding::Big5));
    assert_eq!(InputEncoding::Gbk.to_string(), "GBK");
}

#[test]
fn a_truncated_or_invalid_gbk_or_big5_sequence_is_refused_with_its_line() {
    let dir = tempfile::tempdir().unwrap();
    for (encoding, bytes) in [
        (InputEncoding::Gbk, b"[00:01.00]ok\n[00:02.00]\xC4".to_vec()),
        (
            InputEncoding::Gbk,
            b"[00:01.00]ok\n[00:02.00]\xFF\xFF\n".to_vec(),
        ),
        (
            InputEncoding::Big5,
            b"[00:01.00]ok\n[00:02.00]\xA4\n".to_vec(),
        ),
    ] {
        let path = dir.path().join("bad.lrc");
        std::fs::write(&path, &bytes).unwrap();
        let error = read_captions(&path, "LRC captions", Some(encoding)).unwrap_err();
        assert!(matches!(error, IqlebError::InvalidData { .. }), "{error:?}");
        assert!(error.to_string().contains("line 2"), "{error}");
    }
}

#[test]
fn a_gbk_character_split_across_the_read_buffer_is_decoded() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("long.lrc");
    let line = "[00:01.00]你好\n";
    let text = line.repeat(4000);
    let (bytes, _, _) = encoding_rs::GBK.encode(&text);
    std::fs::write(&path, &bytes).unwrap();
    let read = read_captions(&path, "LRC captions", Some(InputEncoding::Gbk)).unwrap();
    assert_eq!(read.text, text);
}
