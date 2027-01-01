use crate::common::{run_in, stderr_of, stdout_of};
use crate::docx::write_stored_zip;
use std::path::Path;

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8"?><manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.2"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.spreadsheet"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>"#;

const DOCUMENT: &str = r#"<?xml version="1.0" encoding="UTF-8"?><{o}:document-content xmlns:{o}="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:{t}="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:{x}="urn:oasis:names:tc:opendocument:xmlns:text:1.0"><{o}:body><{o}:spreadsheet><{t}:table {t}:name="One"><{t}:table-row><{t}:table-cell {o}:value-type="string"><{x}:p>flag</{x}:p></{t}:table-cell><{t}:table-cell {o}:value-type="string"><{x}:p>text</{x}:p></{t}:table-cell></{t}:table-row><{t}:table-row><{t}:table-cell {o}:value-type="boolean" {o}:boolean-value="1"><{x}:p>TRUE</{x}:p></{t}:table-cell><{t}:table-cell {o}:value-type="string"><{x}:p>a<{x}:tab/>b</{x}:p></{t}:table-cell></{t}:table-row></{t}:table><{t}:table {t}:name="Two"><{t}:table-row><{t}:table-cell {o}:value-type="string"><{x}:p>n</{x}:p></{t}:table-cell></{t}:table-row><{t}:table-row><{t}:table-cell {o}:value-type="float" {o}:value="7"><{x}:p>7</{x}:p></{t}:table-cell></{t}:table-row></{t}:table></{o}:spreadsheet></{o}:body></{o}:document-content>"#;

pub(crate) fn write_ods(dir: &Path, name: &str, o: &str, t: &str, x: &str) {
    let content = DOCUMENT
        .replace("{o}", o)
        .replace("{t}", t)
        .replace("{x}", x);
    write_ods_content(&dir.join(name), content.as_bytes());
}

pub(crate) fn write_ods_content(path: &Path, content: &[u8]) {
    write_stored_zip(
        path,
        0,
        &[
            (
                "mimetype",
                b"application/vnd.oasis.opendocument.spreadsheet",
            ),
            ("META-INF/manifest.xml", MANIFEST.as_bytes()),
            ("content.xml", content),
        ],
    );
}

fn run(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let output = run_in(dir, args);
    (output.status.code(), stdout_of(&output), stderr_of(&output))
}

fn fan_out(dir: &Path, name: &str) -> Vec<String> {
    let (code, _, stderr) = run(dir, &["convert", name, "--to", "csv", "--sheet", "all"]);
    assert_eq!(code, Some(0), "{stderr}");
    let stem = name.trim_end_matches(".ods");
    ["One", "Two"]
        .iter()
        .map(|sheet| std::fs::read_to_string(dir.join(format!("{stem}-{sheet}.csv"))).unwrap())
        .collect()
}

#[test]
fn every_sheet_of_a_renamed_prefix_workbook_converts_like_the_standard_one() {
    let dir = tempfile::tempdir().unwrap();
    write_ods(dir.path(), "std.ods", "office", "table", "text");
    write_ods(dir.path(), "renamed.ods", "o", "t", "x");
    let standard = fan_out(dir.path(), "std.ods");
    assert_eq!(standard, ["flag,text\ntrue,a\tb\n", "n\n7\n"]);
    assert_eq!(fan_out(dir.path(), "renamed.ods"), standard);
}

#[test]
fn listing_the_sheets_of_a_renamed_prefix_workbook_matches_the_standard_one() {
    let dir = tempfile::tempdir().unwrap();
    write_ods(dir.path(), "std.ods", "office", "table", "text");
    write_ods(dir.path(), "renamed.ods", "o", "t", "x");
    let (code, standard, _) = run(dir.path(), &["inspect", "std.ods", "--list-sheets"]);
    assert_eq!(code, Some(0));
    let (code, renamed, _) = run(dir.path(), &["inspect", "renamed.ods", "--list-sheets"]);
    assert_eq!(code, Some(0));
    assert_eq!(renamed.replace("renamed", "std"), standard);
    assert!(
        renamed.contains("One") && renamed.contains("Two"),
        "{renamed}"
    );
}
