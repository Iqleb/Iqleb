pub(super) use crate::common::options::pdf_options;
pub(super) use crate::common::rich::page_texts;
pub(super) use crate::common::utf16::utf16_hex;
use std::path::{Path, PathBuf};

use iqleb_core::rich_content::Presentation;
use iqleb_core::ConvertReport;

pub(super) fn corpus(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("pptx")
        .join(name)
}

pub(super) fn render_deck(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("deck-render")
        .join("decks")
        .join(format!("{name}.pptx"))
}

pub(super) fn to_pdf(input: &Path, dir: &Path) -> (PathBuf, ConvertReport) {
    let output = dir.join(format!(
        "{}.pdf",
        input.file_name().unwrap().to_string_lossy()
    ));
    let report = iqleb_core::convert(input, &output, &pdf_options(), |_| {}).unwrap();
    (output, report)
}

pub(super) fn presentation(input: &Path) -> Presentation {
    iqleb_core::rich_content::read_pptx(input)
        .unwrap()
        .presentation
}

pub(super) fn page_count(bytes: &[u8]) -> usize {
    String::from_utf8_lossy(bytes)
        .matches("/Type /Page ")
        .count()
}
