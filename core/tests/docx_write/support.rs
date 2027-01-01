use crate::common::packages::zip_part;
pub(super) use crate::common::rich::{text_paragraph as paragraph, PNG as IMAGE_BYTES};
use iqleb_core::rich_content::{read_markdown, write_docx, Document};
use std::path::PathBuf;
use tempfile::TempDir;

pub(super) fn output_path(directory: &TempDir, name: &str) -> PathBuf {
    directory.path().join(name)
}

pub(super) fn attribute_values(xml: &str, element: &str, attribute: &str) -> Vec<i64> {
    let opening = format!("<{element} ");
    let key = format!("{attribute}=\"");
    xml.split(&opening)
        .skip(1)
        .map(|tail| {
            let tail = &tail[..tail.find('>').expect("element end")];
            let value = &tail[tail.find(&key).expect("attribute") + key.len()..];
            value[..value.find('"').expect("quote")]
                .parse()
                .expect("integer")
        })
        .collect()
}

pub(super) fn package_part_of(document: &Document, name: &str, part: &str) -> String {
    let directory = tempfile::tempdir().expect("test output directory");
    let output = output_path(&directory, name);
    write_docx(document, &output).expect("write fixture");
    zip_part(&output, part)
}

pub(super) fn style_xml<'a>(styles: &'a str, id: &str) -> &'a str {
    let start = styles
        .find(&format!("w:styleId=\"{id}\""))
        .unwrap_or_else(|| panic!("style {id} is defined"));
    let end = styles[start..].find("</w:style>").expect("style end") + start;
    &styles[start..end]
}

pub(super) fn style_xml_named<'a>(styles: &'a str, name: &str) -> &'a str {
    let start = styles
        .find(&format!("<w:name w:val=\"{name}\"/>"))
        .unwrap_or_else(|| panic!("style named {name} is defined"));
    let end = styles[start..].find("</w:style>").expect("style end") + start;
    &styles[start..end]
}

pub(super) const STYLED_MARKDOWN: &str = "# One\n\n## Two\n\n### Three\n\n#### Four\n\n##### Five\n\n###### Six\n\nBody with `code` and [link](http://example.com) and **bold**.\n\n```\ncode block\n```\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\n| C |\n|---|\n| 3 |\n";

pub(super) fn styled_document() -> Document {
    read_markdown(STYLED_MARKDOWN)
        .expect("read markdown")
        .document
}
