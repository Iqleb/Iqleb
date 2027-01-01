use crate::common::rich::{body_paragraphs, text as paragraph_text};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use iqleb_core::rich_content::{pdf_to_docx, Document, DocumentBlock};
use iqleb_core::ConversionCancellation;
use tempfile::TempDir;

pub(super) const ARABIC: &str =
    "\u{645}\u{631}\u{62d}\u{628}\u{627} \u{628}\u{627}\u{644}\u{639}\u{627}\u{644}\u{645}";
pub(super) const HEBREW: &str = "\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd}";
pub(super) const MIXED: &str =
    "Report \u{645}\u{631}\u{62d}\u{628}\u{627} \u{5e9}\u{5dc}\u{5d5}\u{5dd} 2026";

pub(super) fn sorted_characters(text: &str) -> Vec<char> {
    let mut characters: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    characters.sort_unstable();
    characters
}

pub(super) fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("pdf")
        .join(name)
}

pub(super) fn output(directory: &TempDir, name: &str) -> PathBuf {
    directory.path().join(name)
}

pub(super) fn source_snapshot(path: &Path) -> (Vec<u8>, u64, std::time::SystemTime) {
    let metadata = fs::metadata(path).expect("source metadata");
    (
        fs::read(path).expect("source bytes"),
        metadata.len(),
        metadata.modified().expect("source modified time"),
    )
}

pub(super) fn assert_source_unchanged(path: &Path, before: &(Vec<u8>, u64, std::time::SystemTime)) {
    let metadata = fs::metadata(path).expect("source metadata after conversion");
    assert_eq!(
        fs::read(path).expect("source bytes after conversion"),
        before.0
    );
    assert_eq!(metadata.len(), before.1);
    assert_eq!(
        metadata
            .modified()
            .expect("source modified time after conversion"),
        before.2
    );
}

pub(super) fn valid_jpeg() -> Vec<u8> {
    let image = DynamicImage::ImageRgb8(RgbImage::from_pixel(1, 1, Rgb([0xD2, 0x28, 0x28])));
    let mut output = Cursor::new(Vec::new());
    image
        .write_to(&mut output, ImageFormat::Jpeg)
        .expect("encode valid JPEG fixture");
    output.into_inner()
}

pub(super) fn image_xobject(filter: &str, data: &[u8]) -> Vec<u8> {
    let length = data.len();
    let dictionary = format!("<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter {filter} /Length {length} >>");
    [dictionary.as_bytes(), b"\nstream\n", data, b"\nendstream"].concat()
}

pub(super) fn stream(body: &str) -> String {
    format!("<< /Length {} >>\nstream\n{body}\nendstream", body.len())
}

pub(super) fn pdf_from_objects(version: &str, objects: &[impl AsRef<[u8]>]) -> Vec<u8> {
    let mut data = format!("%PDF-{version}\n").into_bytes();
    for (index, object) in objects.iter().enumerate() {
        data.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
        data.extend_from_slice(object.as_ref());
        data.extend_from_slice(b"\nendobj\n");
    }
    data.extend_from_slice(b"trailer << /Root 1 0 R >>\n%%EOF\n");
    data
}

fn text_pdf(content: &[u8]) -> Vec<u8> {
    let length = format!("<< /Length {} >>\nstream\n", content.len());
    let objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R >>".to_vec(),
        [length.as_bytes(), content, b"\nendstream"].concat(),
    ];
    pdf_from_objects("1.7", &objects)
}

pub(super) fn write_text_pdf(
    directory: &TempDir,
    name: &str,
    content: impl AsRef<[u8]>,
) -> PathBuf {
    let path = output(directory, name);
    fs::write(&path, text_pdf(content.as_ref())).expect("write text PDF fixture");
    path
}

pub(super) fn docx_xml_of_pdf(bytes: &[u8]) -> Result<String, String> {
    let directory = tempfile::tempdir().unwrap();
    let source = output(&directory, "source.pdf");
    fs::write(&source, bytes).expect("write PDF");
    let destination = output(&directory, "converted.docx");
    pdf_to_docx(&source, &destination, &ConversionCancellation::new())
        .map_err(|error| error.to_string())?;
    Ok(document_xml_of_docx(&destination))
}

pub(super) fn text_pdf_to_docx(content: impl AsRef<[u8]>) -> Result<String, String> {
    docx_xml_of_pdf(&text_pdf(content.as_ref()))
}

pub(super) fn converted_xml(content: &str) -> String {
    text_pdf_to_docx(content).unwrap_or_else(|error| panic!("{content:.200}: {error}"))
}

pub(super) fn refusal(content: &str) -> String {
    text_pdf_to_docx(content).expect_err(&format!("{content:.200}"))
}

pub(super) fn font_pdf_to_docx(
    page: &str,
    content: &str,
    objects: &[String],
) -> Result<String, String> {
    let mut all = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        format!("<< /Type /Page /Parent 2 0 R {page} /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>"),
        stream(content),
    ];
    all.extend_from_slice(objects);
    docx_xml_of_pdf(&pdf_from_objects("1.7", &all))
}

pub(super) fn write_jpeg_pdf(directory: &TempDir, name: &str, full_page: bool) -> PathBuf {
    let content = if full_page {
        "q 612 0 0 792 0 0 cm /Im1 Do Q"
    } else {
        "BT /F1 12 Tf 1 0 0 1 72 720 Tm (Editable caption) Tj ET q 100 0 0 100 72 500 cm /Im1 Do Q"
    };
    write_sized_jpeg_pdf(directory, name, "0 0 612 792", content)
}

pub(super) fn write_sized_jpeg_pdf(
    directory: &TempDir,
    name: &str,
    media_box: &str,
    content: &str,
) -> PathBuf {
    let path = output(directory, name);
    let objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [{media_box}] /Resources << /XObject << /Im1 5 0 R >> >> /Contents 4 0 R >>").into_bytes(),
        stream(content).into_bytes(),
        image_xobject("/DCTDecode", &valid_jpeg()),
    ];
    fs::write(&path, pdf_from_objects("1.7", &objects)).expect("write JPEG PDF fixture");
    path
}

pub(super) fn text(block: &DocumentBlock) -> &str {
    match block {
        DocumentBlock::Paragraph(paragraph) => &paragraph.runs[0].text,
        other => panic!("expected paragraph, found {other:?}"),
    }
}

pub(super) fn document_xml_of_docx(path: &Path) -> String {
    crate::common::packages::zip_part(path, "word/document.xml")
}

pub(super) fn attribute_of(xml: &str, element: &str, attribute: &str) -> i64 {
    let tail = &xml[xml.find(&format!("<{element} ")).expect("element")..];
    let tail = &tail[..tail.find('>').expect("element end")];
    let key = format!("{attribute}=\"");
    let value = &tail[tail.find(&key).expect("attribute") + key.len()..];
    value[..value.find('"').expect("quote")]
        .parse()
        .expect("integer")
}

pub(super) fn text_page(lines: &[&str]) -> String {
    let mut content = String::new();
    for (index, line) in lines.iter().enumerate() {
        content.push_str(&format!(
            "BT /F1 12 Tf 72 {} Td ({line}) Tj ET\n",
            720 - 20 * index as i32
        ));
    }
    content
}

pub(super) fn image_page() -> String {
    "q 612 0 0 792 0 0 cm /Im1 Do Q".into()
}

pub(super) fn write_pdf(directory: &TempDir, name: &str, pages: &[String]) -> PathBuf {
    write_pdf_with(directory, name, pages, "", None)
}

pub(super) fn write_pdf_with(
    directory: &TempDir,
    name: &str,
    pages: &[String],
    catalog_entries: &str,
    title: Option<&str>,
) -> PathBuf {
    let path = directory.path().join(name);
    let count = pages.len();
    let image = 3 + 2 * count;
    let info = image + 1;
    let kids: String = (0..count)
        .map(|index| format!("{} 0 R ", 3 + index))
        .collect();
    let mut bytes = format!(
        "%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R {catalog_entries} >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [{kids}] /Count {count} >>\nendobj\n"
    )
    .into_bytes();
    for (index, content) in pages.iter().enumerate() {
        let page = 3 + index;
        let contents = 3 + count + index;
        bytes.extend_from_slice(
            format!(
                "{page} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /XObject << /Im1 {image} 0 R >> >> /Contents {contents} 0 R >>\nendobj\n{contents} 0 obj\n{}\nendobj\n",
                stream(content)
            )
            .as_bytes(),
        );
    }
    bytes.extend_from_slice(format!("{image} 0 obj\n").as_bytes());
    bytes.extend_from_slice(&image_xobject("/DCTDecode", &valid_jpeg()));
    bytes.extend_from_slice(b"\nendobj\n");
    let info_entry = match title {
        Some(title) => {
            bytes.extend_from_slice(
                format!("{info} 0 obj\n<< /Title ({title}) >>\nendobj\n").as_bytes(),
            );
            format!(" /Info {info} 0 R")
        }
        None => String::new(),
    };
    bytes.extend_from_slice(format!("trailer << /Root 1 0 R{info_entry} >>\n%%EOF\n").as_bytes());
    fs::write(&path, bytes).expect("write PDF fixture");
    path
}

pub(super) fn paragraph_texts(document: &Document) -> Vec<String> {
    body_paragraphs(document).map(paragraph_text).collect()
}
