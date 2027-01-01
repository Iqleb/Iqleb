use super::support::*;
use iqleb_core::rich_content::{
    read_markup_bytes, Document, DocumentBlock, MarkupReadError, MarkupSyntax, TextDirection,
};

const SYNTAXES: [MarkupSyntax; 2] = [MarkupSyntax::AsciiDoc, MarkupSyntax::Rst];

fn directions(document: &Document) -> Vec<TextDirection> {
    document.sections[0]
        .blocks
        .iter()
        .filter_map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => Some(paragraph.style.direction),
            _ => None,
        })
        .collect()
}

#[test]
fn a_byte_order_mark_is_ignored() {
    for syntax in SYNTAXES {
        let report = read_markup_bytes(b"\xEF\xBB\xBFtext\n", syntax).unwrap();
        assert_eq!(plain(&report.document), "text");
    }
}

#[test]
fn invalid_utf8_is_refused_with_its_position() {
    for syntax in SYNTAXES {
        let error = read_markup_bytes(b"ok\nbad \xFF byte\n", syntax).unwrap_err();
        assert_eq!(
            error,
            MarkupReadError::InvalidUtf8 {
                offset: 7,
                line: 2,
                byte: 0xFF
            }
        );
        assert_eq!(error.kind(), "invalid-utf8");
    }
}

#[test]
fn utf16_text_is_named_and_refused() {
    let bytes: Vec<u8> = "= Title\n"
        .encode_utf16()
        .flat_map(|unit| unit.to_le_bytes())
        .collect();
    let mut with_mark = vec![0xFF, 0xFE];
    with_mark.extend(bytes);
    for syntax in SYNTAXES {
        let error = read_markup_bytes(&with_mark, syntax).unwrap_err();
        assert!(
            matches!(
                error,
                MarkupReadError::WideText {
                    encoding: "UTF-16LE",
                    ..
                }
            ),
            "{error:?}"
        );
    }
}

#[test]
fn a_nul_byte_is_refused() {
    for syntax in SYNTAXES {
        let error = read_markup_bytes(b"a\0b\n", syntax).unwrap_err();
        assert_eq!(error, MarkupReadError::InvalidCharacter { offset: 1 });
    }
}

#[test]
fn control_characters_xml_cannot_carry_are_dropped_with_a_note() {
    let document = adoc("a\u{1}b\n");
    assert_eq!(plain(&document), "ab");
    assert_eq!(document.diagnostics.len(), 1);
    assert_eq!(
        document.diagnostics[0].construct,
        "control character U+0001"
    );
}

#[test]
fn line_ending_styles_read_the_same() {
    let lf = "= T\n\n* a\n* b\n\npara\ntwo\n";
    for ending in ["\r\n", "\r"] {
        let text = lf.replace('\n', ending);
        assert_eq!(plain(&adoc(&text)), plain(&adoc(lf)));
    }
    let lf = "Title\n=====\n\n- a\n- b\n\npara\ntwo\n";
    for ending in ["\r\n", "\r"] {
        let text = lf.replace('\n', ending);
        assert_eq!(plain(&rst(&text)), plain(&rst(lf)));
    }
}

#[test]
fn right_to_left_text_keeps_logical_order_and_direction() {
    let arabic = "مرحبا بالعالم";
    let document = adoc(&format!("= عنوان\n\n{arabic}\n\n* بند\n\nEnglish\n"));
    assert_eq!(
        directions(&document),
        [
            TextDirection::RightToLeft,
            TextDirection::RightToLeft,
            TextDirection::RightToLeft,
            TextDirection::LeftToRight
        ]
    );
    assert_eq!(
        plain(&document),
        format!("عنوان\n\n{arabic}\n\n• بند\n\nEnglish")
    );
    let document = rst(&format!("عنوان\n=====\n\n{arabic}\n\n- بند\n\nEnglish\n"));
    assert_eq!(
        directions(&document),
        [
            TextDirection::RightToLeft,
            TextDirection::RightToLeft,
            TextDirection::RightToLeft,
            TextDirection::LeftToRight
        ]
    );
}

#[test]
fn mixed_direction_runs_are_marked_individually() {
    let document = rst("English مرحبا English\n");
    let DocumentBlock::Paragraph(paragraph) = &document.sections[0].blocks[0] else {
        panic!("paragraph expected");
    };
    assert_eq!(paragraph.style.direction, TextDirection::LeftToRight);
}
