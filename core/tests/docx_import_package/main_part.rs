use super::support::*;
use crate::common::to_plain_text;
use crate::docx_import_support::{body_document, DOCUMENT, LIST_STYLES};
use iqleb_core::rich_content::{read_docx, DocumentBlock, HeadingLevel};
use std::fs;

#[test]
fn a_main_part_with_any_name_or_folder_imports_like_word_document_xml() {
    let baseline = baseline_document();
    for main in ["word/main.xml", "docs/main.xml", "main.xml", "a/b/main.xml"] {
        let (_temp, path) = write_entries(&package_entries(main, DOCUMENT, None));
        let report = read_docx(&path).unwrap_or_else(|error| panic!("{main}: {error}"));
        assert_eq!(report.document, baseline, "{main}");
    }
}

#[test]
fn the_renamed_main_part_reads_its_text() {
    let document = body_document("<w:p><w:r><w:t>main part elsewhere</w:t></w:r></w:p>");
    let (temp, path) = write_entries(&package_entries("word/main.xml", &document, None));
    let text = temp.path().join("out.txt");
    to_plain_text(&path, &text).expect("renamed main part converts");
    assert_eq!(
        fs::read_to_string(text).expect("plain text").trim(),
        "main part elsewhere"
    );
}

#[test]
fn styles_resolve_through_the_main_part_relationship() {
    let styles = LIST_STYLES.replace(
        "</w:styles>",
        r#"<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/></w:style></w:styles>"#,
    );
    let document = body_document(
        r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Title</w:t></w:r></w:p>"#,
    );
    let (_temp, path) = write_entries(&package_entries("docs/main.xml", &document, Some(&styles)));
    let report = read_docx(&path).expect("DOCX with relocated styles imports");
    let headings: Vec<_> = report
        .document
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .filter_map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => Some(paragraph.style.heading),
            _ => None,
        })
        .collect();
    assert_eq!(headings, [Some(HeadingLevel::Level1)]);
}

#[test]
fn a_package_with_the_longest_zip_comment_still_imports() {
    let baseline = baseline_document();
    let (_temp, path) = write_entries(&package_entries("word/main.xml", DOCUMENT, None));
    let mut bytes = fs::read(&path).expect("read DOCX fixture");
    let comment_length_at = bytes.len() - 2;
    bytes[comment_length_at..].copy_from_slice(&u16::MAX.to_le_bytes());
    bytes.extend(vec![b'a'; usize::from(u16::MAX)]);
    fs::write(&path, bytes).expect("write DOCX fixture");

    let report = read_docx(&path).expect("DOCX with a long comment imports");

    assert_eq!(report.document, baseline);
}
