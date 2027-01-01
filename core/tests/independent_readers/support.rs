use std::path::{Path, PathBuf};
use std::process::Command;

use iqleb_core::rich_content::{
    read_odt, write_docx, write_epub, write_odt, Document, DocumentBlock, Paragraph,
};
use serde_json::Value;
use tempfile::TempDir;

use super::tool::run_tool;

pub(super) struct Written {
    directory: TempDir,
    pub(super) path: PathBuf,
}

impl Written {
    pub(super) fn directory(&self) -> &Path {
        self.directory.path()
    }
}

pub(super) fn write_to_disk(document: &Document) -> Written {
    let report = write_odt(document, &|| false).expect("the document writes");
    let written = place("odt");
    std::fs::write(&written.path, report.bytes).expect("write the ODT");
    written
}

pub(super) fn docx_on_disk(document: &Document) -> Written {
    let written = place("docx");
    write_docx(document, &written.path).expect("the document writes");
    written
}

pub(super) fn epub_on_disk(document: &Document) -> Written {
    let written = place("epub");
    let report = write_epub(document, "Fallback title", &|| false).expect("the document writes");
    std::fs::write(&written.path, report.bytes).expect("write the EPUB");
    written
}

pub(super) fn place(extension: &str) -> Written {
    let directory = TempDir::new().expect("tempdir");
    let path = directory.path().join(format!("output.{extension}"));
    Written { directory, path }
}

pub(super) fn iqleb_reading(odt: &Written) -> Document {
    read_odt(&odt.path)
        .expect("Iqleb reads its own output")
        .document
}

pub(super) fn soffice_convert(odt: &Written, target: &str) -> String {
    soffice_convert_to(odt, target, target.split(':').next().expect("an extension"))
}

pub(super) fn soffice_text(odt: &Written) -> Vec<String> {
    soffice_convert_to(odt, "txt:Text (encoded):UTF8", "txt")
        .trim_start_matches('\u{feff}')
        .lines()
        .map(|line| line.trim().to_owned())
        .filter(|line| !line.is_empty())
        .collect()
}

pub(super) fn soffice_convert_to(odt: &Written, target: &str, extension: &str) -> String {
    let profile = odt.directory().join("profile");
    let out = odt.directory().join("converted");
    run_tool(
        Command::new("soffice")
            .env("LC_ALL", "C.UTF-8")
            .arg(format!(
                "-env:UserInstallation=file://{}",
                profile.display()
            ))
            .args(["--headless", "--convert-to", target, "--outdir"])
            .arg(&out)
            .arg(&odt.path),
    );
    let produced = out.join(format!("output.{extension}"));
    std::fs::read_to_string(&produced)
        .unwrap_or_else(|error| panic!("{} was not produced: {error}", produced.display()))
}

pub(super) fn pandoc_json(written: &Written) -> Value {
    let format = written.path.extension().expect("an extension");
    let json = run_tool(
        Command::new("pandoc")
            .args(["-t", "json", "-f"])
            .arg(format)
            .arg(&written.path),
    );
    serde_json::from_str(&json).expect("pandoc JSON")
}

pub(super) fn pandoc_media(written: &Written) -> Vec<Vec<u8>> {
    let folder = written.directory().join("media");
    run_tool(
        Command::new("pandoc")
            .args(["-t", "json"])
            .arg("--extract-media")
            .arg(&folder)
            .arg(&written.path),
    );
    let mut found = Vec::new();
    let mut folders = vec![folder];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).expect("the media folder") {
            let path = entry.expect("a media entry").path();
            if path.is_dir() {
                folders.push(path);
            } else {
                found.push(std::fs::read(path).expect("a media file"));
            }
        }
    }
    found
}

pub(super) fn paragraph_text(paragraph: &Paragraph) -> String {
    paragraph.runs.iter().map(|run| run.text.as_str()).collect()
}

pub(super) fn paragraphs_in_order(document: &Document) -> Vec<&Paragraph> {
    let mut found = Vec::new();
    for block in document.sections.iter().flat_map(|section| &section.blocks) {
        match block {
            DocumentBlock::Paragraph(paragraph) => found.push(paragraph),
            DocumentBlock::Table(table) => found.extend(
                table
                    .rows
                    .iter()
                    .flat_map(|row| &row.cells)
                    .flat_map(|cell| &cell.paragraphs),
            ),
            DocumentBlock::Image(_) | DocumentBlock::PageBreak => {}
        }
    }
    found
}

pub(super) fn iqleb_texts(document: &Document) -> Vec<String> {
    paragraphs_in_order(document)
        .into_iter()
        .map(paragraph_text)
        .collect()
}

pub(super) fn pandoc_texts(json: &Value) -> Vec<String> {
    let mut found = Vec::new();
    collect_blocks(&json["blocks"], &mut found);
    found
}

fn collect_blocks(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::Object(object) => match object.get("t").and_then(Value::as_str) {
            Some("Para" | "Plain") => found.push(inline_text(&object["c"])),
            Some("Header") => found.push(inline_text(&object["c"][2])),
            _ => object
                .values()
                .for_each(|inner| collect_blocks(inner, found)),
        },
        Value::Array(items) => items.iter().for_each(|inner| collect_blocks(inner, found)),
        _ => {}
    }
}

pub(super) fn inline_text(value: &Value) -> String {
    match value {
        Value::Object(object) => match object.get("t").and_then(Value::as_str) {
            Some("Str") => object["c"].as_str().unwrap_or_default().to_owned(),
            Some("Space" | "SoftBreak") => " ".to_owned(),
            Some("LineBreak") => "\n".to_owned(),
            _ => inline_text(&object["c"]),
        },
        Value::Array(items) => items.iter().map(inline_text).collect(),
        _ => String::new(),
    }
}

pub(super) fn assert_lines_end_with(actual: &[String], expected: &[String]) {
    assert_eq!(
        actual.len(),
        expected.len(),
        "{actual:?} against {expected:?}"
    );
    for (line, text) in actual.iter().zip(expected) {
        assert!(
            line.ends_with(text.as_str()),
            "{line:?} does not end with {text:?}"
        );
    }
}

pub(super) fn assert_same(actual: &[String], expected: &[String]) {
    assert_eq!(actual, expected);
}
