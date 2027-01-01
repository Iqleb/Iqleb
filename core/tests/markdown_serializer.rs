use iqleb_core::rich_content::{
    read_markdown, write_markdown, Document, DocumentBlock, DocumentSection, HeadingLevel, Link,
    Paragraph, ParagraphStyle, Run, SimpleTable, TableCell, TableRow, TextStyle, PAGE_BREAK_MARKER,
};

use super::markdown_support::{assert_one_diagnostic_for, blocks, paragraph, paragraph_text};

#[test]
fn serializer_is_deterministic_and_escapes_supported_content() {
    let document = Document {
        sections: vec![DocumentSection {
            blocks: vec![
                DocumentBlock::Paragraph(Paragraph {
                    style: ParagraphStyle {
                        heading: Some(HeadingLevel::Level2),
                        ..ParagraphStyle::default()
                    },
                    runs: vec![Run {
                        text: "Heading".into(),
                        ..Run::default()
                    }],
                    list: None,
                    continues_item: None,
                }),
                DocumentBlock::Paragraph(Paragraph {
                    runs: vec![
                        Run {
                            text: "plain # [x] ".into(),
                            ..Run::default()
                        },
                        Run {
                            text: "em".into(),
                            style: TextStyle {
                                italic: true,
                                ..TextStyle::default()
                            },
                            ..Run::default()
                        },
                        Run {
                            text: " ".into(),
                            ..Run::default()
                        },
                        Run {
                            text: "strong".into(),
                            style: TextStyle {
                                bold: true,
                                ..TextStyle::default()
                            },
                            ..Run::default()
                        },
                        Run {
                            text: " ".into(),
                            ..Run::default()
                        },
                        Run {
                            text: "a`b".into(),
                            style: TextStyle {
                                name: Some("code".into()),
                                ..TextStyle::default()
                            },
                            ..Run::default()
                        },
                        Run {
                            text: "site".into(),
                            link: Some(Link {
                                target: "https://example.com/a".into(),
                                title: Some("Example".into()),
                            }),
                            ..Run::default()
                        },
                    ],
                    ..Paragraph::default()
                }),
                DocumentBlock::Table(SimpleTable {
                    header: true,
                    rows: vec![
                        TableRow {
                            cells: vec![
                                TableCell {
                                    paragraphs: vec![paragraph("A|B")],
                                },
                                TableCell {
                                    paragraphs: vec![paragraph("C")],
                                },
                            ],
                        },
                        TableRow {
                            cells: vec![
                                TableCell {
                                    paragraphs: vec![paragraph("1")],
                                },
                                TableCell {
                                    paragraphs: vec![paragraph("2")],
                                },
                            ],
                        },
                    ],
                    ..SimpleTable::default()
                }),
                DocumentBlock::PageBreak,
            ],
            ..DocumentSection::default()
        }],
        ..Document::default()
    };

    let first = write_markdown(&document).expect("serialize");
    let second = write_markdown(&document).expect("serialize again");
    assert_eq!(first, second);
    assert!(first.diagnostics.is_empty());
    assert_eq!(
        first.markdown,
        format!(
            "## Heading\n\nplain \\# \\[x\\] *em* **strong** ``a`b``[site](<https://example.com/a> \"Example\")\n\n| A\\|B | C |\n| --- | --- |\n| 1 | 2 |\n\n{PAGE_BREAK_MARKER}\n"
        )
    );
    assert_eq!(
        read_markdown(&first.markdown)
            .expect("re-read deterministic output")
            .document,
        document
    );
}

#[test]
fn supported_model_round_trips_and_canonical_markdown_is_idempotent() {
    let source = format!(
        "### Report\n\nText with *emphasis*, **strength**, `a``b`, and [link](https://example.com/x).\n\n| Key | Value |\n| --- | --- |\n| one | two |\n\n{PAGE_BREAK_MARKER}\n"
    );
    let first = read_markdown(&source).expect("initial parse");
    assert!(first.document.diagnostics.is_empty());
    let canonical = write_markdown(&first.document).expect("canonical write");
    assert!(canonical.diagnostics.is_empty());
    let second = read_markdown(&canonical.markdown).expect("canonical parse");
    assert_eq!(second.document, first.document);
    let canonical_again = write_markdown(&second.document).expect("second write");
    assert_eq!(canonical_again, canonical);
}

#[test]
fn code_spaces_entities_and_block_prefixes_round_trip_exactly() {
    let document = Document {
        sections: vec![DocumentSection {
            blocks: vec![
                DocumentBlock::Paragraph(Paragraph {
                    runs: vec![Run {
                        text: " code ".into(),
                        style: TextStyle {
                            name: Some("code".into()),
                            ..TextStyle::default()
                        },
                        ..Run::default()
                    }],
                    ..Paragraph::default()
                }),
                DocumentBlock::Paragraph(paragraph("&copy; &#169;")),
                DocumentBlock::Paragraph(paragraph("1. item")),
                DocumentBlock::Paragraph(paragraph("    indented")),
                DocumentBlock::Paragraph(Paragraph {
                    runs: vec![Run {
                        text: "`edge`".into(),
                        style: TextStyle {
                            name: Some("code".into()),
                            ..TextStyle::default()
                        },
                        ..Run::default()
                    }],
                    ..Paragraph::default()
                }),
            ],
            ..DocumentSection::default()
        }],
        ..Document::default()
    };
    let written = write_markdown(&document).expect("lossless escaping");
    assert!(written.diagnostics.is_empty());
    assert!(written.markdown.contains("\\&copy; \\&\\#169;"));
    assert!(written.markdown.contains("1\\. item"));
    assert!(written.markdown.contains("&#32;   indented"));
    assert_eq!(
        read_markdown(&written.markdown)
            .expect("re-read escaped content")
            .document,
        document,
        "serialized as {:?}",
        written.markdown
    );
}

#[test]
fn line_breaks_and_block_prefix_text_round_trip_without_stray_syntax() {
    let heading = Paragraph {
        style: ParagraphStyle {
            heading: Some(HeadingLevel::Level1),
            ..ParagraphStyle::default()
        },
        ..paragraph("Annual Report\n2026")
    };
    let document = Document {
        sections: vec![DocumentSection {
            blocks: [
                paragraph("Line with trailing break\n"),
                heading,
                paragraph("2026."),
                paragraph("Title\n====="),
                paragraph("End."),
            ]
            .into_iter()
            .map(DocumentBlock::Paragraph)
            .collect(),
            ..DocumentSection::default()
        }],
        ..Document::default()
    };

    let written = write_markdown(&document).expect("serialize breaks");

    assert_eq!(
        written.markdown,
        "Line with trailing break\n\n# Annual Report 2026\n\n2026\\.\n\nTitle\\\n\\=====\n\nEnd.\n"
    );
    for construct in ["trailing line break", "heading line break"] {
        assert_one_diagnostic_for(&written.diagnostics, construct);
    }
    let reread = read_markdown(&written.markdown).expect("re-read breaks");
    let texts: Vec<String> = blocks(&reread.document)
        .iter()
        .map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => paragraph_text(paragraph),
            other => panic!("expected a paragraph, found {other:?}"),
        })
        .collect();
    assert_eq!(
        texts,
        [
            "Line with trailing break",
            "Annual Report 2026",
            "2026.",
            "Title\n=====",
            "End.",
        ]
    );
}
