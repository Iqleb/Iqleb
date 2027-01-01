use crate::common::options::options_for;
use std::fs;
use std::path::PathBuf;

use iqleb_core::rich_content::{read_pdf, Document, DocumentPageContent, PageElementContent};
use iqleb_core::{convert, OutputFormat};

pub(super) const LEFT: f64 = 72.0;
pub(super) const CHAR: f64 = 6.0;
pub(super) const LINKS_PER_PAGE: usize = 512;
pub(super) const EXAMPLE: &str = "https://example.com/";

pub(super) fn line(y: u32, text: &str) -> String {
    format!("BT /F1 10 Tf {LEFT} {y} Td ({text}) Tj ET\n")
}

pub(super) fn span(y: u32, from: usize, to: usize) -> [f64; 4] {
    [
        LEFT + CHAR * from as f64,
        f64::from(y) - 2.0,
        LEFT + CHAR * to as f64,
        f64::from(y) + 10.0,
    ]
}

pub(super) fn rect_text(rect: [f64; 4]) -> String {
    format!("[{} {} {} {}]", rect[0], rect[1], rect[2], rect[3])
}

pub(super) fn uri_annotation(rect: [f64; 4], uri: &str) -> String {
    format!(
        "<< /Type /Annot /Subtype /Link /Rect {} /Border [0 0 0] /A << /S /URI /URI ({uri}) >> >>",
        rect_text(rect)
    )
}

pub(super) fn pdf(content: &str, catalog: &str, extras: &[String], annots: &[String]) -> Vec<u8> {
    let first = 6 + extras.len();
    let refs: String = (0..annots.len())
        .map(|index| format!("{} 0 R ", first + index))
        .collect();
    let mut out = format!(
        "%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R {catalog} >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R /Annots [{refs}] >>\nendobj\n4 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>\nendobj\n",
        content.len()
    );
    for (index, object) in extras.iter().chain(annots).enumerate() {
        out.push_str(&format!("{} 0 obj\n{object}\nendobj\n", index + 6));
    }
    out.push_str("trailer\n<< /Size 99999 /Root 1 0 R >>\n%%EOF\n");
    out.into_bytes()
}

pub(super) fn plain(content: &str, annots: &[String]) -> Vec<u8> {
    pdf(content, "", &[], annots)
}

pub(super) fn written(bytes: &[u8]) -> (tempfile::TempDir, PathBuf) {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("links.pdf");
    fs::write(&path, bytes).unwrap();
    (directory, path)
}

pub(super) fn document(bytes: &[u8]) -> Document {
    let (_directory, path) = written(bytes);
    read_pdf(&path).expect("the PDF imports").document
}

pub(super) fn paragraphs(document: &Document) -> Vec<&iqleb_core::rich_content::Paragraph> {
    let mut found = Vec::new();
    for page in &document.pages {
        let DocumentPageContent::Semantic(elements) = &page.content else {
            continue;
        };
        for element in elements {
            if let PageElementContent::Paragraph(paragraph) = &element.content {
                found.push(paragraph);
            }
        }
    }
    found
}

pub(super) fn links(document: &Document) -> Vec<(String, String)> {
    paragraphs(document)
        .into_iter()
        .flat_map(|paragraph| &paragraph.runs)
        .filter_map(|run| {
            run.link
                .as_ref()
                .map(|link| (run.text.clone(), link.target.clone()))
        })
        .collect()
}

pub(super) fn texts(document: &Document) -> Vec<String> {
    paragraphs(document)
        .into_iter()
        .map(|paragraph| paragraph.runs.iter().map(|run| run.text.as_str()).collect())
        .collect()
}

pub(super) fn convert_to(bytes: &[u8], to: OutputFormat) -> Vec<u8> {
    let (directory, path) = written(bytes);
    let destination = directory.path().join("converted");
    let options = options_for(to);
    convert(&path, &destination, &options, |_| {}).expect("the PDF converts");
    fs::read(&destination).unwrap()
}

pub(super) fn zip_part(archive: &[u8], matching: impl Fn(&str) -> bool) -> String {
    use std::io::Read;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(archive)).unwrap();
    let mut combined = String::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let name = entry
            .name()
            .map(|name| name.into_owned())
            .unwrap_or_default();
        if matching(&name) {
            let mut text = String::new();
            if entry.read_to_string(&mut text).is_ok() {
                combined.push_str(&text);
            }
        }
    }
    combined
}

pub(super) fn grid(links: usize) -> (String, Vec<String>) {
    let mut content = String::new();
    for row in 0..60u32 {
        content.push_str(&format!(
            "BT /F1 4 Tf {LEFT} {} Td ({}) Tj ET\n",
            780 - 5 * row,
            vec!["a"; 100].join(" ")
        ));
    }
    let annots = (0..links)
        .map(|index| {
            let (row, column) = ((index / 100) as u32, index % 100);
            let y = f64::from(780 - 5 * row);
            let left = LEFT + 2.4 * (2 * column) as f64;
            uri_annotation(
                [left, y - 0.5, left + 2.4, y + 4.5],
                &format!("https://example.com/{index}"),
            )
        })
        .collect();
    (content, annots)
}
