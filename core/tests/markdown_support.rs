use iqleb_core::rich_content::{
    read_markdown, read_markdown_bytes, write_markdown, Diagnostic, Document, DocumentBlock,
    DocumentSection, HeadingLevel, Paragraph, ParagraphStyle, Run, SimpleTable, TableCell,
    TableRow, TextStyle,
};

pub(super) fn paragraph(text: &str) -> Paragraph {
    Paragraph {
        runs: vec![Run {
            text: text.into(),
            ..Run::default()
        }],
        ..Paragraph::default()
    }
}

pub(super) fn blocks(document: &Document) -> &[DocumentBlock] {
    &document.sections[0].blocks
}

pub(super) fn paragraph_text(paragraph: &Paragraph) -> String {
    paragraph.runs.iter().map(|run| run.text.as_str()).collect()
}

pub(super) fn plain_paragraph_texts(document: &Document) -> Vec<String> {
    blocks(document)
        .iter()
        .map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => {
                let style = ParagraphStyle {
                    name: paragraph
                        .style
                        .name
                        .clone()
                        .filter(|name| name != "Iqleb tight"),
                    ..paragraph.style.clone()
                };
                assert_eq!(style, ParagraphStyle::default());
                paragraph_text(paragraph)
            }
            other => panic!("expected a plain paragraph, found {other:?}"),
        })
        .collect()
}

pub(super) fn assert_no_list_diagnostic(diagnostics: &[Diagnostic]) {
    assert!(diagnostics
        .iter()
        .all(|diagnostic| diagnostic.construct != "list"));
}

pub(super) fn refusal(bytes: &[u8]) -> String {
    read_markdown_bytes(bytes)
        .expect_err("input must be refused")
        .to_string()
}

pub(super) fn word(text: &str, bold: bool, italic: bool) -> (String, bool, bool) {
    (text.into(), bold, italic)
}

pub(super) fn paragraph_document(runs: Vec<Run>) -> Document {
    Document {
        sections: vec![DocumentSection {
            blocks: vec![DocumentBlock::Paragraph(Paragraph {
                runs,
                ..Paragraph::default()
            })],
            ..DocumentSection::default()
        }],
        ..Document::default()
    }
}

pub(super) fn table_document(runs: Vec<Run>) -> Document {
    Document {
        sections: vec![DocumentSection {
            blocks: vec![DocumentBlock::Table(SimpleTable {
                header: true,
                rows: vec![
                    TableRow {
                        cells: vec![TableCell {
                            paragraphs: vec![Paragraph {
                                runs,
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
            })],
            ..DocumentSection::default()
        }],
        ..Document::default()
    }
}

pub(super) fn plain_run(text: &str) -> Run {
    Run {
        text: text.into(),
        ..Run::default()
    }
}

pub(super) fn heading_document(runs: Vec<Run>) -> Document {
    let mut document = paragraph_document(runs);
    if let DocumentBlock::Paragraph(paragraph) = &mut document.sections[0].blocks[0] {
        paragraph.style.heading = Some(HeadingLevel::Level1);
    }
    document
}

pub(super) fn styled_run(text: &str, bold: bool, italic: bool) -> Run {
    Run {
        text: text.into(),
        style: TextStyle {
            bold,
            italic,
            ..TextStyle::default()
        },
        ..Run::default()
    }
}

pub(super) fn markdown_of(runs: Vec<Run>) -> String {
    let document = Document {
        sections: vec![DocumentSection {
            blocks: vec![DocumentBlock::Paragraph(Paragraph {
                runs,
                ..Paragraph::default()
            })],
            ..DocumentSection::default()
        }],
        ..Document::default()
    };
    write_markdown(&document)
        .expect("write split runs")
        .markdown
}

pub(super) fn formatted_run(
    text: &str,
    bold: bool,
    italic: bool,
    format: fn(&mut TextStyle),
) -> Run {
    let mut run = styled_run(text, bold, italic);
    format(&mut run.style);
    run
}

pub(super) fn assert_one_diagnostic_for(diagnostics: &[Diagnostic], construct: &str) {
    let matching = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.construct == construct)
        .count();
    assert_eq!(matching, 1, "{construct}: {diagnostics:?}");
}

pub(super) fn styled(text: &str, bold: bool, italic: bool, code: bool) -> Run {
    Run {
        text: text.into(),
        style: TextStyle {
            bold,
            italic,
            name: code.then(|| "code".to_owned()),
            ..TextStyle::default()
        },
        ..Run::default()
    }
}

pub(super) fn all_paragraph_texts(source: &str) -> Vec<String> {
    let report = read_markdown(source).expect("markdown reads");
    blocks(&report.document)
        .iter()
        .filter_map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => Some(paragraph_text(paragraph)),
            _ => None,
        })
        .collect()
}

pub(super) fn code_run(text: &str, bold: bool, italic: bool) -> Run {
    Run {
        text: text.into(),
        style: TextStyle {
            name: Some("code".into()),
            bold,
            italic,
            ..TextStyle::default()
        },
        ..Run::default()
    }
}
