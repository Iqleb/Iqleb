use std::path::{Path, PathBuf};

use iqleb_core::OutputFormat;
use tempfile::TempDir;

use super::docx_unreferenced_xml_entry::{docx_with_main, RELATIONSHIP_BASE, WORD_NAMESPACE};

fn nested(tag: &str, depth: usize) -> String {
    format!("<{tag}>").repeat(depth) + &format!("</{tag}>").repeat(depth)
}

fn document(body: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?><w:document xmlns:w=\"{WORD_NAMESPACE}\" xmlns:r=\"{RELATIONSHIP_BASE}\"><w:body>{body}</w:body></w:document>"
    )
}

fn hello() -> String {
    "<w:p><w:r><w:t>Hello</w:t></w:r></w:p>".to_owned()
}

fn docx(
    body: &str,
    document_relationships: &[(&str, &str)],
    parts: &[(&str, String)],
) -> (TempDir, PathBuf) {
    let parts: Vec<_> = parts
        .iter()
        .map(|(name, text)| (*name, text.as_bytes()))
        .collect();
    docx_with_main(document(body).as_bytes(), document_relationships, &parts)
}

fn convert(path: &Path) -> Result<String, String> {
    super::docx_unreferenced_xml_entry::convert(path, OutputFormat::Markdown)
}

fn web_settings(depth: usize) -> (&'static str, String) {
    (
        "word/webSettings.xml",
        format!(
            "<w:webSettings xmlns:w=\"{WORD_NAMESPACE}\">{}</w:webSettings>",
            nested("w:div", depth)
        ),
    )
}

#[test]
fn web_settings_nested_past_the_depth_limit_does_not_block_conversion() {
    for depth in [31, 40, 1000] {
        let (_temp, path) = docx(
            &hello(),
            &[("webSettings", "webSettings.xml")],
            &[web_settings(depth)],
        );
        assert_eq!(
            convert(&path).expect("converts").trim(),
            "Hello",
            "depth {depth}"
        );
    }
}

#[test]
fn parts_the_reader_never_opens_are_not_depth_scanned() {
    let deep = format!("<root>{}</root>", nested("n", 200));
    let parts = [
        ("word/settings.xml", deep.clone()),
        ("word/fontTable.xml", deep.clone()),
        ("word/theme/theme1.xml", deep.clone()),
        ("word/comments.xml", deep.clone()),
        ("customXml/item1.xml", deep.clone()),
        ("docProps/app.xml", deep),
    ];
    let (_temp, path) = docx(&hello(), &[], &parts);
    assert_eq!(convert(&path).expect("converts").trim(), "Hello");
}

#[test]
fn the_main_document_nested_past_the_depth_limit_is_refused_by_name() {
    let body = format!("{}{}", nested("w:sdt", 40), hello());
    let (_temp, path) = docx(&body, &[], &[]);
    let message = convert(&path).expect_err("refused");
    assert!(
        message.contains("word/document.xml: XML element depth is 33, above the 32 limit"),
        "{message}"
    );
}

#[test]
fn a_header_nested_past_the_depth_limit_is_refused_by_name() {
    let body = format!(
        "{}<w:sectPr><w:headerReference w:type=\"default\" r:id=\"rId1\"/></w:sectPr>",
        hello()
    );
    let header = format!(
        "<w:hdr xmlns:w=\"{WORD_NAMESPACE}\">{}</w:hdr>",
        nested("w:sdt", 40)
    );
    let (_temp, path) = docx(
        &body,
        &[("header", "header1.xml")],
        &[("word/header1.xml", header)],
    );
    let message = convert(&path).expect_err("refused");
    assert!(
        message.contains("word/header1.xml: XML element depth is 41, above the 32 limit"),
        "{message}"
    );
}

#[test]
fn default_named_styles_and_numbering_nested_past_the_depth_limit_are_refused_by_name() {
    for (name, root) in [
        ("word/styles.xml", "w:styles"),
        ("word/numbering.xml", "w:numbering"),
    ] {
        let part = format!(
            "<{root} xmlns:w=\"{WORD_NAMESPACE}\">{}</{root}>",
            nested("w:x", 40)
        );
        let (_temp, path) = docx(&hello(), &[], &[(name, part)]);
        let message = convert(&path).expect_err("refused");
        assert!(
            message.contains(&format!("{name}: XML element depth")),
            "{message}"
        );
    }
}

#[test]
fn a_decompression_bomb_in_an_unread_part_is_still_refused() {
    let padding = " ".repeat(70 * 1024 * 1024);
    let part = format!("<w:webSettings xmlns:w=\"{WORD_NAMESPACE}\">{padding}</w:webSettings>");
    let (_temp, path) = docx(
        &hello(),
        &[("webSettings", "webSettings.xml")],
        &[("word/webSettings.xml", part)],
    );
    let message = convert(&path).expect_err("refused");
    assert!(message.contains("limit-exceeded"), "{message}");
}

#[test]
fn an_unread_part_keeps_the_other_xml_refusals() {
    let part =
        format!("<!DOCTYPE x [<!ENTITY a \"b\">]><w:webSettings xmlns:w=\"{WORD_NAMESPACE}\"/>");
    let (_temp, path) = docx(
        &hello(),
        &[("webSettings", "webSettings.xml")],
        &[("word/webSettings.xml", part)],
    );
    assert!(convert(&path).expect_err("refused").contains("DOCTYPE"));
}
