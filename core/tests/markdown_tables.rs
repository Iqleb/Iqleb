use iqleb_core::rich_content::{
    read_markdown, write_markdown, Document, DocumentBlock, DocumentSection, HeadingLevel, Link,
    Paragraph, Run, SimpleTable, TableCell, TableRow, TextStyle, PAGE_BREAK_MARKER,
};

use super::markdown_support::{blocks, paragraph, paragraph_text};

#[test]
fn supported_commonmark_and_gfm_tables_map_to_the_document_model() {
    let markdown = format!(
        "# Title\n\nPlain *emphasis*, **strong**, `code` and [site](https://example.com/path \"Example\").\n\n| name | value |\n| --- | --- |\n| alpha | beta |\n\n{PAGE_BREAK_MARKER}\n"
    );

    let report = read_markdown(&markdown).expect("supported Markdown");
    assert!(report.document.diagnostics.is_empty());
    let blocks = blocks(&report.document);
    assert_eq!(blocks.len(), 4);

    let DocumentBlock::Paragraph(heading) = &blocks[0] else {
        panic!("first block should be a heading paragraph");
    };
    assert_eq!(heading.style.heading, Some(HeadingLevel::Level1));
    assert_eq!(paragraph_text(heading), "Title");

    let DocumentBlock::Paragraph(body) = &blocks[1] else {
        panic!("second block should be a paragraph");
    };
    assert_eq!(
        paragraph_text(body),
        "Plain emphasis, strong, code and site."
    );
    assert!(body
        .runs
        .iter()
        .any(|run| run.text == "emphasis" && run.style.italic));
    assert!(body
        .runs
        .iter()
        .any(|run| run.text == "strong" && run.style.bold));
    assert!(body
        .runs
        .iter()
        .any(|run| run.text == "code" && run.style.name.as_deref() == Some("code")));
    let linked = body
        .runs
        .iter()
        .find(|run| run.text == "site")
        .expect("linked run");
    assert_eq!(
        linked.link,
        Some(Link {
            target: "https://example.com/path".into(),
            title: Some("Example".into()),
        })
    );

    let DocumentBlock::Table(table) = &blocks[2] else {
        panic!("third block should be a table");
    };
    assert_eq!(table.rows.len(), 2);
    assert_eq!(table.rows[0].cells.len(), 2);
    assert_eq!(
        paragraph_text(&table.rows[0].cells[0].paragraphs[0]),
        "name"
    );
    assert_eq!(
        paragraph_text(&table.rows[1].cells[1].paragraphs[0]),
        "beta"
    );
    assert!(matches!(blocks[3], DocumentBlock::PageBreak));
}

#[test]
fn table_code_span_pipes_escape_and_round_trip() {
    let document = Document {
        sections: vec![DocumentSection {
            blocks: vec![
                DocumentBlock::Paragraph(Paragraph {
                    runs: vec![Run {
                        text: "a | b".into(),
                        style: TextStyle {
                            name: Some("code".into()),
                            ..TextStyle::default()
                        },
                        ..Run::default()
                    }],
                    ..Paragraph::default()
                }),
                DocumentBlock::Table(SimpleTable {
                    header: true,
                    rows: vec![
                        TableRow {
                            cells: vec![TableCell {
                                paragraphs: vec![Paragraph {
                                    runs: vec![Run {
                                        text: "a | b".into(),
                                        style: TextStyle {
                                            name: Some("code".into()),
                                            ..TextStyle::default()
                                        },
                                        ..Run::default()
                                    }],
                                    ..Paragraph::default()
                                }],
                            }],
                        },
                        TableRow {
                            cells: vec![TableCell {
                                paragraphs: vec![paragraph("c")],
                            }],
                        },
                    ],
                    ..SimpleTable::default()
                }),
            ],
            ..DocumentSection::default()
        }],
        ..Document::default()
    };

    let written = write_markdown(&document).expect("write table code span");
    assert_eq!(
        written.markdown,
        "`a | b`\n\n| `a \\| b` |\n| --- |\n| c |\n"
    );

    let reparsed = read_markdown(&written.markdown)
        .expect("re-read table code span")
        .document;
    assert_eq!(reparsed, document, "serialized as {:?}", written.markdown);
}

#[test]
fn table_link_titles_keep_table_structure_and_round_trip() {
    for title in [
        "A B",
        "A|B",
        "A\nB",
        "A\r\nB",
        "say \"hi\" \\ there",
        "a|b\n\"c\"\\",
    ] {
        let link_cell = Paragraph {
            runs: vec![Run {
                text: "support".into(),
                link: Some(Link {
                    target: "https://example.com/".into(),
                    title: Some(title.into()),
                }),
                ..Run::default()
            }],
            ..Paragraph::default()
        };
        let document = Document {
            sections: vec![DocumentSection {
                blocks: vec![DocumentBlock::Table(SimpleTable {
                    header: true,
                    rows: vec![TableRow {
                        cells: vec![
                            TableCell {
                                paragraphs: vec![link_cell],
                            },
                            TableCell {
                                paragraphs: vec![paragraph("right")],
                            },
                        ],
                    }],
                    ..SimpleTable::default()
                })],
                ..DocumentSection::default()
            }],
            ..Document::default()
        };

        let written = write_markdown(&document).expect("write table link title");
        let reparsed = read_markdown(&written.markdown)
            .expect("re-read table link title")
            .document;
        assert_eq!(
            reparsed, document,
            "title {title:?}: {:?}",
            written.markdown
        );
    }
}

#[test]
fn table_alignment_and_multiline_cells_produce_diagnostics() {
    let aligned = read_markdown("| A |\n| :---: |\n| B |\n").expect("aligned table");
    assert!(aligned
        .document
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.construct == "table alignment"));

    let table = Document {
        sections: vec![DocumentSection {
            blocks: vec![DocumentBlock::Table(SimpleTable {
                header: true,
                rows: vec![TableRow {
                    cells: vec![TableCell {
                        paragraphs: vec![paragraph("line1\nline2")],
                    }],
                }],
                ..SimpleTable::default()
            })],
            ..DocumentSection::default()
        }],
        ..Document::default()
    };
    let written = write_markdown(&table).expect("normalize multiline cell");
    assert!(written
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.construct == "table-cell line break"));
    let reparsed = read_markdown(&written.markdown).expect("re-read table");
    let DocumentBlock::Table(table) = &blocks(&reparsed.document)[0] else {
        panic!("table");
    };
    assert_eq!(
        paragraph_text(&table.rows[0].cells[0].paragraphs[0]),
        "line1 line2"
    );
}
