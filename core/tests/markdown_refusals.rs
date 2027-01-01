use iqleb_core::rich_content::{
    read_markdown, read_markdown_bytes, write_markdown, Document, DocumentBlock, DocumentSection,
    MarkdownReadError, MarkdownWriteError,
};

use crate::common::utf16::utf16;

use super::markdown_support::{blocks, paragraph, paragraph_text, refusal};

fn utf32(text: &str, big_endian: bool, mark: bool) -> Vec<u8> {
    let mut bytes = Vec::new();
    for character in std::iter::once('\u{feff}')
        .filter(|_| mark)
        .chain(text.chars())
    {
        let value = character as u32;
        bytes.extend(if big_endian {
            value.to_be_bytes()
        } else {
            value.to_le_bytes()
        });
    }
    bytes
}

#[test]
fn a_windows_1252_file_is_refused_with_the_byte_offset_and_line() {
    assert_eq!(
        refusal(b"# t\n\nsmart \x93quote\x94 and caf\xe9\n"),
        "Markdown input is not valid UTF-8: invalid byte 0x93 at offset 11 (line 3); \
         re-save the file as UTF-8"
    );
}

#[test]
fn a_truncated_multibyte_sequence_at_the_end_is_refused_with_its_position() {
    assert_eq!(
        refusal(b"a\nb\xe2\x82"),
        "Markdown input is not valid UTF-8: invalid byte 0xE2 at offset 3 (line 2); \
         re-save the file as UTF-8"
    );
}

#[test]
fn utf16_and_utf32_files_are_named_with_or_without_a_byte_order_mark() {
    let text = "# Hi\n\ntext \u{e9} \u{2713}\n";
    for (bytes, name) in [
        (utf16(text, true, true), "UTF-16LE"),
        (utf16(text, true, false), "UTF-16BE"),
        (utf16(text, false, true), "UTF-16LE"),
        (utf16(text, false, false), "UTF-16BE"),
        (utf32(text, false, true), "UTF-32LE"),
        (utf32(text, true, true), "UTF-32BE"),
        (utf32(text, false, false), "UTF-32LE"),
        (utf32(text, true, false), "UTF-32BE"),
    ] {
        let message = refusal(&bytes);
        assert!(
            message.contains(&format!("looks like {name} text"))
                && message.ends_with("re-save the file as UTF-8"),
            "{name}: {message}"
        );
    }
}

#[test]
fn a_lone_nul_byte_keeps_its_message() {
    assert_eq!(
        refusal(b"\0\0\0\0"),
        "Markdown input contains a NUL byte at offset 0"
    );
    for bytes in [&b"ab\0cd"[..], b"a\nb\0c", b"a\0"] {
        assert!(refusal(bytes).contains("contains a NUL byte at offset"));
    }
    assert_eq!(
        refusal(b"before\0after"),
        "Markdown input contains a NUL byte at offset 6"
    );
}

#[test]
fn a_utf8_byte_order_mark_still_converts() {
    let report = read_markdown_bytes(b"\xef\xbb\xbf# Hi\n").expect("BOM is skipped");
    assert_eq!(report.document.sections[0].blocks.len(), 1);
}

#[test]
fn malformed_text_refuses_and_incomplete_markup_recovers_deterministically() {
    let invalid = read_markdown_bytes(&[b'o', b'k', 0xff]).expect_err("invalid UTF-8");
    assert_eq!(
        invalid,
        MarkdownReadError::InvalidUtf8 {
            offset: 2,
            line: 1,
            byte: 0xff
        }
    );
    assert_eq!(invalid.kind(), "invalid-utf8");
    let nul = read_markdown("before\0after").expect_err("NUL must refuse");
    assert_eq!(nul, MarkdownReadError::InvalidCharacter { offset: 6 });
    assert_eq!(nul.kind(), "invalid-input");

    let incomplete = "**unclosed [label](https://example.com";
    let first = read_markdown(incomplete).expect("CommonMark recovery");
    let second = read_markdown(incomplete).expect("same recovery");
    assert_eq!(first, second);
    let paragraph = match &blocks(&first.document)[0] {
        DocumentBlock::Paragraph(paragraph) => paragraph,
        _ => panic!("paragraph"),
    };
    assert_eq!(paragraph_text(paragraph), incomplete);
}

#[test]
fn parser_and_writer_limits_refuse_before_unbounded_work() {
    let oversized_invalid = vec![0xff; 64 * 1024 * 1024 + 1];
    let error = read_markdown_bytes(&oversized_invalid).expect_err("input size wins over UTF-8");
    assert!(matches!(error, MarkdownReadError::InputTooLarge { .. }));
    assert_eq!(error.kind(), "limit-exceeded");
    drop(oversized_invalid);

    let deeply_nested = format!("{}deep\n", "> ".repeat(40));
    let error = read_markdown(&deeply_nested).expect_err("nesting budget");
    assert!(matches!(
        error,
        MarkdownReadError::LimitExceeded {
            resource: "nesting depth",
            ..
        }
    ));

    let oversized_model_text = format!("{}\n", "x".repeat(8 * 1024 * 1024 + 1));
    let error = read_markdown(&oversized_model_text).expect_err("reader model-text budget");
    assert!(matches!(
        error,
        MarkdownReadError::LimitExceeded {
            resource: "model text bytes",
            ..
        }
    ));

    let too_much_model_text = Document {
        sections: vec![DocumentSection {
            blocks: vec![DocumentBlock::Paragraph(paragraph(
                &"x".repeat(8 * 1024 * 1024 + 1),
            ))],
            ..DocumentSection::default()
        }],
        ..Document::default()
    };
    let error = write_markdown(&too_much_model_text).expect_err("writer model-text budget");
    assert!(matches!(
        error,
        MarkdownWriteError::LimitExceeded {
            resource: "model text bytes",
            ..
        }
    ));
}
