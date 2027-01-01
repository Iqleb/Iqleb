use crate::common::options::options_for;
use iqleb_core::rich_content::{read_docx, Document, DocumentBlock, ParagraphStyle};
use iqleb_core::{convert, OutputFormat};
use std::fs;

pub(super) fn paragraph_text(block: &DocumentBlock) -> String {
    match block {
        DocumentBlock::Paragraph(paragraph) => {
            paragraph.runs.iter().map(|run| run.text.as_str()).collect()
        }
        other => panic!("expected paragraph, found {other:?}"),
    }
}

pub(super) fn paragraph_texts(document: &Document) -> Vec<String> {
    document.sections[0]
        .blocks
        .iter()
        .map(|block| {
            let DocumentBlock::Paragraph(paragraph) = block else {
                panic!("expected a plain paragraph, found {block:?}");
            };
            let style = ParagraphStyle {
                name: paragraph
                    .style
                    .name
                    .clone()
                    .filter(|name| name != "Iqleb tight"),
                ..paragraph.style.clone()
            };
            assert_eq!(style, ParagraphStyle::default());
            paragraph_text(block)
        })
        .collect()
}

pub(super) fn markdown_to_docx_document(name: &str, markdown: &str) -> Document {
    let directory = tempfile::tempdir().expect("temporary directory");
    let source = directory.path().join(format!("{name}.md"));
    let output = directory.path().join(format!("{name}.docx"));
    fs::write(&source, markdown).expect("Markdown input");
    convert(&source, &output, &options_for(OutputFormat::Docx), |_| {})
        .expect("Markdown conversion");
    read_docx(&output).expect("reopen generated DOCX").document
}
