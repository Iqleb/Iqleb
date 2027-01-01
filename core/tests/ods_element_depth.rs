use crate::common::options::options_for;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use iqleb_core::{convert_to_writer, OutputFormat};
use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const LIMIT: usize = 32;
const NAMESPACES: &str = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\"";
const CELL_DEPTH: usize = 3;

fn nested(tag: &str, depth: usize) -> String {
    format!("<{tag}>").repeat(depth) + &format!("</{tag}>").repeat(depth)
}

fn unclosed(tag: &str, depth: usize) -> String {
    format!("<{tag}>").repeat(depth)
}

fn content_with(inside_spreadsheet: &str) -> String {
    format!(
        "<office:document-content {NAMESPACES} office:version=\"1.3\"><office:body><office:spreadsheet><table:table table:name=\"Sheet1\"><table:table-row><table:table-cell office:value-type=\"string\"><text:p>hello</text:p></table:table-cell></table:table-row></table:table>{inside_spreadsheet}</office:spreadsheet></office:body></office:document-content>"
    )
}

fn manifest_with(inside: &str) -> String {
    format!(
        "<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.3\"><manifest:file-entry manifest:full-path=\"/\" manifest:media-type=\"application/vnd.oasis.opendocument.spreadsheet\"/>{inside}</manifest:manifest>"
    )
}

fn ods(content: &str, manifest: &str) -> (TempDir, PathBuf) {
    let temp = tempfile::tempdir().expect("fixture directory");
    let path = temp.path().join("input.ods");
    let mut zip = ZipWriter::new(File::create(&path).expect("create workbook"));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zip.start_file("mimetype", stored).expect("start mimetype");
    zip.write_all(b"application/vnd.oasis.opendocument.spreadsheet")
        .expect("write mimetype");
    for (name, text) in [
        ("META-INF/manifest.xml", manifest),
        ("content.xml", content),
    ] {
        zip.start_file(name, options).expect("start part");
        zip.write_all(text.as_bytes()).expect("write part");
    }
    zip.finish().expect("finish workbook");
    (temp, path)
}

fn convert(path: &Path) -> Result<String, String> {
    let mut bytes = Vec::new();
    let options = options_for(OutputFormat::Csv);
    convert_to_writer(path, &options, &mut bytes, |_| {}).map_err(|error| error.to_string())?;
    Ok(String::from_utf8(bytes).expect("UTF-8 CSV"))
}

fn refusal(part: &str, depth: usize) -> String {
    format!("{part}: XML element depth is {depth}, above the {LIMIT} limit")
}

fn assert_converts(content: &str, manifest: &str) {
    let (_temp, path) = ods(content, manifest);
    assert_eq!(convert(&path).expect("converts").trim(), "hello");
    assert_eq!(iqleb_core::sheet_names(&path).expect("lists"), ["Sheet1"]);
}

fn assert_refused(content: &str, manifest: &str, part: &str, depth: usize) {
    let (_temp, path) = ods(content, manifest);
    let message = convert(&path).expect_err("refused");
    assert!(message.contains(&refusal(part, depth)), "{message}");
    assert!(message.contains("input.ods"), "{message}");
    let listing = iqleb_core::sheet_names(&path).expect_err("listing refused");
    assert!(
        listing.to_string().contains(&refusal(part, depth)),
        "{listing}"
    );
}

#[test]
fn content_nested_to_the_limit_converts() {
    assert_converts(
        &content_with(&nested("a", LIMIT - CELL_DEPTH)),
        &manifest_with(""),
    );
}

#[test]
fn content_nested_one_past_the_limit_is_refused() {
    assert_refused(
        &content_with(&nested("a", LIMIT - CELL_DEPTH + 1)),
        &manifest_with(""),
        "content.xml",
        LIMIT + 1,
    );
}

#[test]
fn content_left_open_past_the_limit_is_refused_by_depth() {
    let content = format!(
        "<office:document-content {NAMESPACES}><office:body><office:spreadsheet>{}",
        unclosed("a", 1000)
    );
    assert_refused(&content, &manifest_with(""), "content.xml", LIMIT + 1);
}

#[test]
fn a_manifest_nested_to_the_limit_converts() {
    assert_converts(&content_with(""), &manifest_with(&nested("a", LIMIT - 1)));
}

#[test]
fn a_manifest_nested_one_past_the_limit_is_refused() {
    assert_refused(
        &content_with(""),
        &manifest_with(&nested("a", LIMIT)),
        "META-INF/manifest.xml",
        LIMIT + 1,
    );
}

#[test]
fn self_closing_elements_comments_and_cdata_do_not_count() {
    let flat = "<a/>".repeat(100) + "<!-- <a><a><a> -->";
    assert_converts(
        &content_with(&format!(
            "{flat}{}<text:p><![CDATA[<a><a>]]></text:p>",
            nested("a", LIMIT - CELL_DEPTH - 1)
        )),
        &manifest_with(""),
    );
}

#[test]
fn text_with_an_entity_before_the_root_does_not_end_the_depth_scan() {
    let content = format!(
        "x&amp;<office:document-content {NAMESPACES}><office:body><office:spreadsheet>{}",
        unclosed("a", 1000)
    );
    assert_refused(&content, &manifest_with(""), "content.xml", LIMIT + 1);
}
