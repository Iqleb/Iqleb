use crate::common::options::options_for;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;

use iqleb_core::{convert_to_writer, OutputFormat};
use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const WORD_NAMESPACE: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const MAIN_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";

const BULLETS: [(&str, &str, &str); 2] = [("bullet", "-", "0"), ("bullet", "o", "1")];
const DECIMAL_THEN_LETTER: [(&str, &str, &str); 2] =
    [("decimal", "%1.", "0"), ("lowerLetter", "%2)", "1")];

fn item(text: &str, level: u8) -> String {
    let run = if text.is_empty() {
        String::new()
    } else {
        format!("<w:r><w:t>{text}</w:t></w:r>")
    };
    format!(
        "<w:p><w:pPr><w:numPr><w:ilvl w:val=\"{level}\"/><w:numId w:val=\"1\"/></w:numPr></w:pPr>{run}</w:p>"
    )
}

fn numbering(levels: &[(&str, &str, &str); 2]) -> String {
    let levels: String = levels
        .iter()
        .map(|(format, text, level)| {
            format!(
                "<w:lvl w:ilvl=\"{level}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{format}\"/><w:lvlText w:val=\"{text}\"/></w:lvl>"
            )
        })
        .collect();
    format!(
        "<w:numbering xmlns:w=\"{WORD_NAMESPACE}\"><w:abstractNum w:abstractNumId=\"0\">{levels}</w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num></w:numbering>"
    )
}

fn docx(body: &str, levels: &[(&str, &str, &str); 2]) -> (TempDir, PathBuf) {
    let types = types_with(&(xml_default("application/xml") + &main_override(MAIN_CONTENT_TYPE)));
    docx_with_content_types(body, levels, &types)
}

fn docx_with_content_types(
    body: &str,
    levels: &[(&str, &str, &str); 2],
    content_types: &str,
) -> (TempDir, PathBuf) {
    let root_rels = "<?xml version=\"1.0\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>";
    let document_rels = "<?xml version=\"1.0\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering\" Target=\"numbering.xml\"/></Relationships>";
    let document = format!(
        "<?xml version=\"1.0\"?><w:document xmlns:w=\"{WORD_NAMESPACE}\"><w:body>{body}</w:body></w:document>"
    );
    let temp = tempfile::tempdir().expect("fixture directory");
    let path = temp.path().join("list.docx");
    let mut zip = ZipWriter::new(File::create(&path).expect("create DOCX"));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, text) in [
        ("[Content_Types].xml", content_types.to_owned()),
        ("_rels/.rels", root_rels.to_owned()),
        ("word/_rels/document.xml.rels", document_rels.to_owned()),
        ("word/document.xml", document),
        ("word/numbering.xml", numbering(levels)),
    ] {
        zip.start_file(name, options).expect("start part");
        zip.write_all(text.as_bytes()).expect("write part");
    }
    zip.finish().expect("finish DOCX");
    (temp, path)
}

fn markdown(path: &std::path::Path) -> String {
    let mut bytes = Vec::new();
    let options = options_for(OutputFormat::Markdown);
    convert_to_writer(path, &options, &mut bytes, |_| {}).expect("DOCX to Markdown");
    String::from_utf8(bytes).expect("UTF-8 Markdown")
}

#[test]
fn a_blank_bullet_keeps_its_nested_item_attached() {
    let body = item("Parent one", 0)
        + &item("", 0)
        + &item("Child of the blank item", 1)
        + &item("Parent two", 0);
    let (_temp, path) = docx(&body, &BULLETS);
    assert_eq!(
        markdown(&path),
        "- Parent one\n\n-\n  - Child of the blank item\n\n- Parent two\n"
    );
}

#[test]
fn a_blank_numbered_item_keeps_its_nested_item_attached() {
    let body = item("", 0) + &item("child", 1) + &item("after", 0);
    let (_temp, path) = docx(&body, &DECIMAL_THEN_LETTER);
    assert_eq!(markdown(&path), "1.\n   1. child\n\n2. after\n");
}

#[test]
fn lists_without_a_blank_parent_are_written_as_before() {
    let nested = item("p", 0) + &item("c", 1) + &item("q", 0);
    let (_temp, path) = docx(&nested, &BULLETS);
    assert_eq!(markdown(&path), "- p\n\n  - c\n\n- q\n");

    let blank_sibling = item("a", 0) + &item("", 0) + &item("b", 0);
    let (_temp, path) = docx(&blank_sibling, &BULLETS);
    assert_eq!(markdown(&path), "- a\n\n-\n\n- b\n");
}

#[test]
fn a_main_part_declared_by_the_xml_default_extension_is_read() {
    let types = types_with(&xml_default(MAIN_CONTENT_TYPE));
    assert_eq!(convert_outcome(&types).as_deref(), Ok("- Only\n"));
}

fn types_with(entries: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>{entries}<Override PartName=\"/word/numbering.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml\"/></Types>"
    )
}

fn main_default(extension: &str) -> String {
    format!("<Default Extension=\"{extension}\" ContentType=\"{MAIN_CONTENT_TYPE}\"/>")
}

fn main_override(content_type: &str) -> String {
    format!("<Override PartName=\"/word/document.xml\" ContentType=\"{content_type}\"/>")
}

fn xml_default(content_type: &str) -> String {
    format!("<Default Extension=\"xml\" ContentType=\"{content_type}\"/>")
}

fn convert_outcome(types: &str) -> Result<String, String> {
    let (_temp, path) = docx_with_content_types(&item("Only", 0), &BULLETS, types);
    let mut bytes = Vec::new();
    let options = options_for(OutputFormat::Markdown);
    convert_to_writer(&path, &options, &mut bytes, |_| {})
        .map(|_| String::from_utf8(bytes).expect("UTF-8 Markdown"))
        .map_err(|error| error.to_string())
}

fn assert_refused(types: &str) {
    let error = convert_outcome(types).expect_err("content types must be refused");
    assert!(error.contains("docx-identity"), "{error}");
}

#[test]
fn a_wrong_override_is_not_rescued_by_a_main_xml_default() {
    assert_refused(&types_with(&format!(
        "{}{}",
        xml_default(MAIN_CONTENT_TYPE),
        main_override("application/xml")
    )));
}

#[test]
fn a_main_default_for_another_extension_does_not_declare_the_main_part() {
    assert_refused(&types_with(&format!(
        "{}{}",
        xml_default("application/xml"),
        main_default("bin")
    )));
}

#[test]
fn a_plain_xml_default_does_not_declare_the_main_part() {
    assert_refused(&types_with(&xml_default("application/xml")));
}

#[test]
fn any_correct_override_declares_the_main_part() {
    for overrides in [
        format!(
            "{}{}",
            main_override(MAIN_CONTENT_TYPE),
            main_override("application/xml")
        ),
        format!(
            "{}{}",
            main_override("application/xml"),
            main_override(MAIN_CONTENT_TYPE)
        ),
    ] {
        let types = types_with(&format!("{}{overrides}", xml_default("application/xml")));
        assert_eq!(convert_outcome(&types).as_deref(), Ok("- Only\n"));
    }
}
