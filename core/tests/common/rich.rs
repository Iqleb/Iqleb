use std::path::Path;

use iqleb_core::rich_content::{
    read_markdown, read_pdf, write_docx, Diagnostic, Document, DocumentBlock, DocumentPageContent,
    DocumentSection, EmbeddedMedia, Image, MediaId, PageElementContent, Paragraph, Run,
    SimpleTable, TextDirection,
};

use super::packages::zip_part;

pub const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x08, 0x1d, 0x63, 0xf8, 0xcf, 0xc0, 0x00,
    0x00, 0x03, 0x01, 0x01, 0x00, 0xc9, 0xfe, 0x92, 0xef, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e,
    0x44, 0xae, 0x42, 0x60, 0x82,
];

pub fn blocks(document: &Document) -> &[DocumentBlock] {
    &document.sections[0].blocks
}

pub fn text(paragraph: &Paragraph) -> String {
    paragraph.runs.iter().map(|run| run.text.as_str()).collect()
}

pub fn paragraphs(document: &Document) -> Vec<&Paragraph> {
    blocks(document)
        .iter()
        .filter_map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => Some(paragraph),
            _ => None,
        })
        .collect()
}

pub fn body_paragraphs(document: &Document) -> impl Iterator<Item = &Paragraph> {
    document
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .filter_map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => Some(paragraph),
            _ => None,
        })
}

pub fn paragraph_texts(document: &Document) -> Vec<String> {
    paragraphs(document).into_iter().map(text).collect()
}

pub fn tables(document: &Document) -> Vec<&SimpleTable> {
    blocks(document)
        .iter()
        .filter_map(|block| match block {
            DocumentBlock::Table(table) => Some(table),
            _ => None,
        })
        .collect()
}

pub fn diagnostic_constructs(document: &Document) -> Vec<&str> {
    document
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.construct.as_str())
        .collect()
}

pub fn diagnostic<'a>(document: &'a Document, construct: &str) -> Option<&'a Diagnostic> {
    document
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.construct == construct)
}

pub fn images(document: &Document) -> usize {
    blocks(document)
        .iter()
        .filter(|block| matches!(block, DocumentBlock::Image(_)))
        .count()
}

pub fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut output = String::new();
    for chunk in bytes.chunks(3) {
        let value = chunk.iter().enumerate().fold(0u32, |acc, (index, &byte)| {
            acc | u32::from(byte) << (16 - 8 * index)
        });
        for index in 0..4 {
            if index <= chunk.len() {
                output.push(ALPHABET[(value >> (18 - 6 * index) & 63) as usize] as char);
            } else {
                output.push('=');
            }
        }
    }
    output
}

pub fn text_paragraph(text: &str) -> Paragraph {
    Paragraph {
        runs: vec![Run {
            text: text.to_owned(),
            ..Run::default()
        }],
        ..Paragraph::default()
    }
}

pub fn document_of(blocks: Vec<DocumentBlock>) -> Document {
    Document {
        sections: vec![DocumentSection {
            blocks,
            ..DocumentSection::default()
        }],
        ..Document::default()
    }
}

pub fn with_media(
    mut document: Document,
    id: &str,
    media_type: &str,
    bytes: Vec<u8>,
) -> (Document, MediaId) {
    let media = MediaId(id.to_owned());
    document.media.insert(
        media.clone(),
        EmbeddedMedia {
            media_type: media_type.to_owned(),
            bytes,
        },
    );
    (document, media)
}

pub fn image_block(media: &MediaId, alt: Option<&str>) -> DocumentBlock {
    DocumentBlock::Image(Image {
        media: media.clone(),
        alt_text: alt.map(str::to_owned),
        description: None,
        size: None,
        flip_horizontal: false,
        flip_vertical: false,
        rotation_degrees: 0,
    })
}

pub fn page_texts(pdf: &Path) -> Vec<String> {
    let report = read_pdf(pdf).expect("the PDF reads back");
    report
        .document
        .pages
        .iter()
        .map(|page| {
            let DocumentPageContent::Semantic(elements) = &page.content else {
                panic!("a page stays semantic");
            };
            elements
                .iter()
                .filter_map(|element| match &element.content {
                    PageElementContent::Paragraph(paragraph) => Some(text(paragraph)),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .collect()
}

pub fn table_document(direction: TextDirection) -> Document {
    let mut document = read_markdown("| A | B |\n|---|---|\n| 1 | 2 |\n")
        .expect("read markdown")
        .document;
    for section in &mut document.sections {
        for block in &mut section.blocks {
            if let DocumentBlock::Table(table) = block {
                table.direction = direction;
            }
        }
    }
    document
}

pub fn docx_part_of_markdown(markdown: &str, part: &str) -> String {
    let directory = tempfile::tempdir().expect("test output directory");
    let output = directory.path().join("out.docx");
    let document = read_markdown(markdown).expect("read markdown").document;
    write_docx(&document, &output).expect("write docx");
    zip_part(&output, part)
}
