use crate::common::options::options_for;
use std::fs;
use std::path::{Path, PathBuf};

use iqleb_core::rich_content::{
    read_pdf, Document, DocumentPageContent, HeadingLevel, PageElementContent,
};
use iqleb_core::{convert, OutputFormat};

pub(super) fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("pdf-outline")
        .join(name)
}

pub(super) fn convert_text(source: &Path, to: OutputFormat) -> String {
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("converted");
    let options = options_for(to);
    convert(source, &destination, &options, |_| {}).expect("the PDF converts");
    fs::read_to_string(&destination).expect("text output")
}

pub(super) fn markdown(source: &Path) -> String {
    convert_text(source, OutputFormat::Markdown)
}

pub(super) fn heading_lines(markdown: &str) -> Vec<&str> {
    markdown
        .lines()
        .filter(|line| line.starts_with('#'))
        .collect()
}

pub(super) fn list_lines(markdown: &str) -> Vec<&str> {
    markdown
        .lines()
        .filter(|line| {
            let line = line.trim_start();
            line.starts_with("- ")
                || line
                    .split_once(". ")
                    .is_some_and(|(n, _)| n.parse::<u32>().is_ok())
        })
        .collect()
}

pub(super) struct Outline {
    pub headings: Vec<(HeadingLevel, String)>,
    pub items: Vec<(u8, String)>,
}

pub(super) fn outline(source: &Path) -> Outline {
    outline_of(&read_pdf(source).expect("the PDF imports").document)
}

pub(super) fn outline_of(document: &Document) -> Outline {
    let mut outline = Outline {
        headings: Vec::new(),
        items: Vec::new(),
    };
    for page in &document.pages {
        let DocumentPageContent::Semantic(elements) = &page.content else {
            continue;
        };
        for element in elements {
            let PageElementContent::Paragraph(paragraph) = &element.content else {
                continue;
            };
            let text: String = paragraph.runs.iter().map(|run| run.text.as_str()).collect();
            if let Some(level) = paragraph.style.heading {
                outline.headings.push((level, text.clone()));
            }
            if let Some(item) = &paragraph.list {
                outline.items.push((item.level, text));
            }
        }
    }
    outline
}

pub(super) fn pdf_bytes(content: &str, catalog_entries: &str, extra_objects: &[String]) -> Vec<u8> {
    let mut out = format!(
        "%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R {catalog_entries} >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>\nendobj\n4 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n",
        content.len()
    );
    for (index, object) in extra_objects.iter().enumerate() {
        out.push_str(&format!("{} 0 obj\n{object}\nendobj\n", index + 6));
    }
    out.push_str("trailer\n<< /Size 99999 /Root 1 0 R >>\n%%EOF\n");
    out.into_bytes()
}

pub(super) fn write(directory: &tempfile::TempDir, name: &str, bytes: &[u8]) -> PathBuf {
    let path = directory.path().join(name);
    fs::write(&path, bytes).unwrap();
    path
}

fn with_written<T>(bytes: &[u8], read: impl FnOnce(&Path) -> T) -> T {
    let directory = tempfile::tempdir().unwrap();
    read(&write(&directory, "built.pdf", bytes))
}

pub(super) fn built_outline(bytes: &[u8]) -> Outline {
    with_written(bytes, outline)
}

pub(super) fn built_markdown(bytes: &[u8]) -> String {
    with_written(bytes, markdown)
}

pub(super) fn headings_of(content: &str) -> Vec<String> {
    heading_lines(&built_markdown(&pdf_bytes(content, "", &[])))
        .into_iter()
        .map(str::to_owned)
        .collect()
}

pub(super) fn items_of(lines: &[(u32, &str)]) -> Vec<(u8, String)> {
    let content: String = lines
        .iter()
        .enumerate()
        .map(|(index, (x, text))| {
            format!("BT /F1 10 Tf {x} {} Td ({text}) Tj ET\n", 700 - 14 * index)
        })
        .collect();
    built_outline(&pdf_bytes(&content, "", &[])).items
}

pub(super) fn levels_of(lines: &[(u32, &str)]) -> Vec<u8> {
    items_of(lines)
        .into_iter()
        .map(|(level, _)| level)
        .collect()
}

pub(super) fn tagged_pdf(content: &str, objects: &[&str]) -> Vec<u8> {
    let objects: Vec<String> = objects.iter().map(|object| (*object).to_owned()).collect();
    pdf_bytes(content, "/StructTreeRoot 6 0 R", &objects)
}
