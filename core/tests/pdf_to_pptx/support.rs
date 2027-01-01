use crate::common::options::options_for;
use std::fs;
use std::path::{Path, PathBuf};

use iqleb_core::rich_content::{read_pptx, ObjectContent, Presentation, SlideElement, SlideObject};
use iqleb_core::{ConvertOptions, ConvertReport, IqlebError, OutputFormat};

use super::super::pdf_to_docx_support::{image_xobject, valid_jpeg};

pub(super) const LETTER: &str = "0 0 612 792";
pub(super) const EMU_PER_POINT: i64 = 12_700;

pub(super) enum Page<'a> {
    Content(&'a str),
    ContentWithImage(&'a str),
    Resourced(&'a str, &'a str),
}

pub(super) fn pdf(media_box: &str, pages: &[Page<'_>]) -> Vec<u8> {
    pdf_with_objects(media_box, pages, &[])
}

pub(super) fn pdf_with_objects(media_box: &str, pages: &[Page<'_>], extra: &[&str]) -> Vec<u8> {
    let image_object = 3 + 2 * pages.len();
    let kids: Vec<String> = (0..pages.len())
        .map(|index| format!("{} 0 R", 3 + 2 * index))
        .collect();
    let mut bytes = format!(
        "%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [{}] /Count {} >>\nendobj\n",
        kids.join(" "),
        pages.len()
    )
    .into_bytes();
    for (index, page) in pages.iter().enumerate() {
        let number = 3 + 2 * index;
        let (content, resources) = match page {
            Page::Content(content) => (*content, String::new()),
            Page::ContentWithImage(content) => (
                *content,
                format!("/Resources << /XObject << /Im1 {image_object} 0 R >> >> "),
            ),
            Page::Resourced(content, resources) => {
                (*content, format!("/Resources << {resources} >> "))
            }
        };
        bytes.extend_from_slice(
            format!(
                "{number} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [{media_box}] {resources}/Contents {} 0 R >>\nendobj\n{} 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n",
                number + 1,
                number + 1,
                content.len()
            )
            .as_bytes(),
        );
    }
    bytes.extend_from_slice(format!("{image_object} 0 obj\n").as_bytes());
    bytes.extend_from_slice(&image_xobject("/DCTDecode", &valid_jpeg()));
    bytes.extend_from_slice(b"\nendobj\n");
    for (index, object) in extra.iter().enumerate() {
        bytes.extend_from_slice(
            format!("{} 0 obj\n{object}\nendobj\n", image_object + 1 + index).as_bytes(),
        );
    }
    bytes.extend_from_slice(b"trailer << /Root 1 0 R >>\n%%EOF\n");
    bytes
}

pub(super) fn source(directory: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = directory.join(name);
    fs::write(&path, bytes).expect("write PDF");
    path
}

pub(super) fn options() -> ConvertOptions {
    options_for(OutputFormat::Pptx)
}

pub(super) fn convert(input: &Path, output: &Path) -> Result<ConvertReport, IqlebError> {
    iqleb_core::convert(input, output, &options(), |_| {})
}

pub(super) fn deck(directory: &Path, bytes: &[u8]) -> (Presentation, ConvertReport, PathBuf) {
    let input = source(directory, "input.pdf", bytes);
    let output = directory.join("output.pptx");
    let report = convert(&input, &output).expect("PDF converts to PPTX");
    let presentation = read_pptx(&output).expect("the PPTX reopens").presentation;
    (presentation, report, output)
}

pub(super) fn objects(presentation: &Presentation, slide: usize) -> Vec<&SlideObject> {
    presentation.slides[slide]
        .elements
        .iter()
        .filter_map(|element| match element {
            SlideElement::Object(object) => Some(&**object),
            _ => None,
        })
        .collect()
}

pub(super) fn text_of(object: &SlideObject) -> Option<String> {
    match &object.content {
        ObjectContent::Shape(shape) => shape.text.as_ref().map(|body| {
            body.paragraphs
                .iter()
                .flat_map(|paragraph| &paragraph.paragraph.runs)
                .map(|run| run.text.as_str())
                .collect::<String>()
        }),
        _ => None,
    }
}
