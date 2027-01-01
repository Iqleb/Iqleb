use std::fs;
use std::path::PathBuf;

use iqleb_core::rich_content::{
    read_markdown, verify_markdown_structure, write_markdown, Document,
};

const SOURCE: &str = "# Title\n\nfirst paragraph\n\nsecond paragraph\n\n- one\n- two\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n```\nline one\nline two\n```\n\nlast paragraph\n";

struct Fixture {
    _directory: tempfile::TempDir,
    document: Document,
    path: PathBuf,
    markdown: String,
}

fn fixture() -> Fixture {
    let document = read_markdown(SOURCE).expect("read markdown").document;
    let markdown = write_markdown(&document).expect("write markdown").markdown;
    let directory = tempfile::tempdir().expect("test directory");
    let path = directory.path().join("out.md");
    fs::write(&path, &markdown).expect("stage output");
    Fixture {
        _directory: directory,
        document,
        path,
        markdown,
    }
}

fn rewrite(fixture: &Fixture, edit: impl FnOnce(&str) -> String) -> u64 {
    let edited = edit(&fixture.markdown);
    assert_ne!(edited, fixture.markdown, "the edit changed nothing");
    fs::write(&fixture.path, &edited).expect("corrupt staged output");
    edited.len() as u64
}

fn stage_of(fixture: &Fixture, reported: u64) -> &'static str {
    verify_markdown_structure(&fixture.document, &fixture.path, reported)
        .expect_err("a corrupted output fails")
        .stage
}

#[test]
fn the_unmodified_output_passes() {
    let fixture = fixture();
    verify_markdown_structure(
        &fixture.document,
        &fixture.path,
        fixture.markdown.len() as u64,
    )
    .expect("pass");
}

#[test]
fn a_dropped_paragraph_fails() {
    let fixture = fixture();
    let reported = rewrite(&fixture, |text| text.replace("second paragraph\n\n", ""));
    assert_eq!(stage_of(&fixture, reported), "block-sequence");
}

#[test]
fn reordered_paragraphs_fail() {
    let fixture = fixture();
    let reported = rewrite(&fixture, |text| {
        text.replace("first paragraph", "TMP")
            .replace("second paragraph", "first paragraph")
            .replace("TMP", "second paragraph")
    });
    assert_eq!(stage_of(&fixture, reported), "block-text");
}

#[test]
fn an_altered_paragraph_fails() {
    let fixture = fixture();
    let reported = rewrite(&fixture, |text| {
        text.replace("last paragraph", "last paragrapx")
    });
    assert_eq!(stage_of(&fixture, reported), "block-text");
}

#[test]
fn an_extra_paragraph_fails() {
    let fixture = fixture();
    let reported = rewrite(&fixture, |text| format!("{text}\ninvented\n"));
    assert_eq!(stage_of(&fixture, reported), "block-sequence");
}

#[test]
fn a_changed_heading_level_fails() {
    let fixture = fixture();
    let reported = rewrite(&fixture, |text| text.replacen("# Title", "## Title", 1));
    assert_eq!(stage_of(&fixture, reported), "block-sequence");
}

#[test]
fn an_unbalanced_fence_fails() {
    let fixture = fixture();
    let reported = rewrite(&fixture, |text| {
        let closing = text.rfind("\n```\n").expect("closing fence");
        format!("{}\n{}", &text[..closing], &text[closing + 5..])
    });
    assert_eq!(stage_of(&fixture, reported), "fences");
}

#[test]
fn a_table_row_with_a_dropped_cell_fails() {
    let fixture = fixture();
    let reported = rewrite(&fixture, |text| text.replace("| 1 | 2 |", "| 1 |"));
    assert_eq!(stage_of(&fixture, reported), "table-shape");
}

#[test]
fn a_dropped_table_row_fails() {
    let fixture = fixture();
    let reported = rewrite(&fixture, |text| text.replace("| 1 | 2 |\n", ""));
    assert_eq!(stage_of(&fixture, reported), "table-shape");
}

#[test]
fn a_byte_length_the_writer_did_not_report_fails() {
    let fixture = fixture();
    let reported = fixture.markdown.len() as u64 + 1;
    assert_eq!(stage_of(&fixture, reported), "length");
}

#[test]
fn a_nul_byte_fails() {
    let fixture = fixture();
    let reported = rewrite(&fixture, |text| text.replacen("first", "fir\u{0}st", 1));
    assert_eq!(stage_of(&fixture, reported), "encoding");
}

#[test]
fn bytes_that_are_not_utf8_fail() {
    let fixture = fixture();
    let mut bytes = fixture.markdown.clone().into_bytes();
    bytes[2] = 0xFF;
    fs::write(&fixture.path, &bytes).expect("corrupt staged output");
    assert_eq!(stage_of(&fixture, bytes.len() as u64), "encoding");
}

#[test]
fn a_missing_file_fails_without_panicking() {
    let fixture = fixture();
    fs::remove_file(&fixture.path).expect("remove");
    assert!(verify_markdown_structure(&fixture.document, &fixture.path, 0).is_err());
}
