pub(super) use crate::pdf_to_docx_support::fixture;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use flate2::write::ZlibEncoder;
use flate2::Compression;
use iqleb_core::rich_content::{
    read_pdf, DocumentPageContent, PageElementContent, PdfImportReport,
};
use tempfile::TempDir;

pub(super) fn write_pdf(directory: &TempDir, name: &str, content: &str) -> PathBuf {
    let path = directory.path().join(name);
    let bytes = format!(
        "%PDF-1.7\n\
1 0 obj\n<< /Type /Catalog /Pages 2 0 R /Title (PDF-1 representative) /Author (Iqleb fixture) >>\nendobj\n\
2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /XObject << /Im1 5 0 R >> >> /Contents 4 0 R >>\nendobj\n\
4 0 obj\n<< /Length {} >>\nstream\n{}\nendstream\nendobj\n\
5 0 obj\n<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length 4 >>\nstream\nJPEG\nendstream\nendobj\n\
trailer << /Root 1 0 R >>\n%%EOF\n",
        content.len(),
        content,
    );
    fs::write(&path, bytes).expect("write PDF fixture");
    path
}

pub(super) fn write_flate_pdf(directory: &TempDir, name: &str, content: &str) -> PathBuf {
    let path = directory.path().join(name);
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(content.as_bytes())
        .expect("compress content fixture");
    let compressed = encoder.finish().expect("finish compression");
    let mut bytes = format!(
        "%PDF-1.7\n\
1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R >>\nendobj\n\
4 0 obj\n<< /Length {} /Filter /FlateDecode >>\nstream\n",
        compressed.len()
    )
    .into_bytes();
    bytes.extend_from_slice(&compressed);
    bytes.extend_from_slice(b"\nendstream\nendobj\ntrailer << /Root 1 0 R >>\n%%EOF\n");
    fs::write(&path, bytes).expect("write compressed PDF fixture");
    path
}

pub(super) fn assert_text_positions(path: &Path, expected: &[(&str, i64, i64)]) {
    let report = read_pdf(path).expect("positioned text imports");
    assert_eq!(report.document.pages.len(), 1);
    let DocumentPageContent::Semantic(elements) = &report.document.pages[0].content else {
        panic!("expected semantic text");
    };
    let actual = elements
        .iter()
        .enumerate()
        .map(|(index, element)| {
            assert_eq!(element.reading_order, index as u32);
            let PageElementContent::Paragraph(paragraph) = &element.content else {
                panic!("expected paragraph");
            };
            assert_eq!(paragraph.runs.len(), 1);
            (
                paragraph.runs[0].text.as_str(),
                element.bounds.x_emu,
                element.bounds.y_emu,
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(actual, expected, "{}", path.display());
}

pub(super) fn spaced_pdf(directory: &TempDir, content: &str) -> String {
    let path = write_pdf(directory, "spaced.pdf", content);
    fs::read_to_string(path).unwrap()
}

pub(super) fn import_built(bytes: Vec<u8>) -> Result<PdfImportReport, String> {
    let directory = tempfile::tempdir().expect("fixture directory");
    let path = directory.path().join("built.pdf");
    fs::write(&path, bytes).expect("write built PDF");
    read_pdf(&path).map_err(|error| error.kind().to_owned())
}

pub(super) fn paragraph_texts(report: &PdfImportReport, page: usize) -> Vec<String> {
    let DocumentPageContent::Semantic(elements) = &report.document.pages[page].content else {
        panic!("page stays semantic");
    };
    elements
        .iter()
        .filter_map(|element| match &element.content {
            PageElementContent::Paragraph(paragraph) => {
                Some(paragraph.runs.iter().map(|run| run.text.as_str()).collect())
            }
            _ => None,
        })
        .collect()
}

pub(super) fn first_page_text(report: &PdfImportReport) -> String {
    paragraph_texts(report, 0).join("\n")
}
