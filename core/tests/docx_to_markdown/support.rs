pub(super) use crate::docx_import_support::{
    fixture as fixture_with_parts, Parts, DOCUMENT, DOCUMENT_RELS,
};
use std::path::PathBuf;
use tempfile::TempDir;

pub(super) fn fixture() -> (TempDir, PathBuf) {
    fixture_with_parts(&Parts::default())
}

pub(super) fn paragraph(runs: &[&str]) -> String {
    let runs: String = runs
        .iter()
        .map(|text| format!("<w:r><w:t xml:space=\"preserve\">{text}</w:t></w:r>"))
        .collect();
    format!("<w:p>{runs}</w:p>")
}

pub(super) fn drawing(caption: &str) -> String {
    format!(
        r#"<w:r><w:drawing><wp:inline><wp:extent cx="914400" cy="914400"/><wp:docPr id="1" name="Picture" descr="{caption}"/><a:graphic><a:graphicData><a:blip r:embed="rImage"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"#
    )
}

pub(super) fn anchored(caption: &str) -> String {
    drawing(caption).replace("wp:inline", "wp:anchor")
}
