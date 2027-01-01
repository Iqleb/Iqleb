use crate::common::options::options_for;
use std::fs;

use super::support::*;
use crate::common::photo_docx::{write_image_docx, SAMPLE_IMAGES};
use iqleb_core::rich_content::{
    write_docx, Document, DocumentBlock, Link, Paragraph, ParagraphStyle, Run, TextDirection,
};
use iqleb_core::{convert, convert_to_writer, OutputFormat};
use tempfile::TempDir;

fn docx_fixture(directory: &TempDir) -> std::path::PathBuf {
    let document: Document = document_of(vec![
        DocumentBlock::Paragraph(Paragraph {
            runs: vec![Run {
                text: "linked".to_owned(),
                link: Some(Link {
                    target: "https://example.com".to_owned(),
                    title: None,
                }),
                ..Run::default()
            }],
            ..Paragraph::default()
        }),
        DocumentBlock::Paragraph(Paragraph {
            style: ParagraphStyle {
                direction: TextDirection::RightToLeft,
                ..ParagraphStyle::default()
            },
            ..text_paragraph("مرحبا")
        }),
    ]);
    let path = directory.path().join("report.docx");
    write_docx(&document, &path).expect("DOCX fixture");
    path
}

#[test]
fn docx_converts_to_html() {
    let directory = TempDir::new().unwrap();
    let input = docx_fixture(&directory);
    let (html, _) = convert_path(&input, &directory.path().join("report.html"));
    assert_well_formed(&html);
    assert_inert(&html);
    assert!(
        html.contains("<a href=\"https://example.com\" rel=\"noopener noreferrer\">linked</a>"),
        "{html}"
    );
    assert!(html.contains("dir=\"rtl\">مرحبا</p>"), "{html}");
    assert!(html.contains("<title>report</title>") || html.contains("<title>linked</title>"));
}

#[test]
fn the_file_and_stdout_routes_agree_byte_for_byte() {
    let directory = TempDir::new().unwrap();
    for (name, bytes) in [
        ("a.md", &b"# T\n\ntext **b**\n"[..]),
        ("b.txt", b"one\n\ntwo\n"),
    ] {
        let input = directory.path().join(name);
        fs::write(&input, bytes).unwrap();
        let output = directory.path().join(format!("{name}.html"));
        let (written, _) = convert_path(&input, &output);
        let options = options_for(OutputFormat::Html);
        let mut piped = Vec::new();
        convert_to_writer(&input, &options, &mut piped, |_| {}).expect("stdout route");
        assert_eq!(written.as_bytes(), piped.as_slice(), "{name}");
    }
    let input = docx_fixture(&directory);
    let (written, _) = convert_path(&input, &directory.path().join("d.html"));
    let options = options_for(OutputFormat::Html);
    let mut piped = Vec::new();
    convert_to_writer(&input, &options, &mut piped, |_| {}).unwrap();
    assert_eq!(written.as_bytes(), piped.as_slice());
}

#[test]
fn a_refused_document_keeps_an_existing_destination() {
    let directory = TempDir::new().unwrap();
    let input = directory.path().join("corrupt.docx");
    fs::write(&input, b"PK\x03\x04truncated").unwrap();
    let output = directory.path().join("corrupt.html");
    fs::write(&output, "old output").unwrap();
    let options = options_for(OutputFormat::Html);
    let error = convert(&input, &output, &options, |_| {}).expect_err("a corrupt DOCX is refused");
    assert_eq!(error.kind(), "document-refused");
    assert_eq!(fs::read_to_string(&output).unwrap(), "old output");
}

#[test]
fn an_existing_destination_is_replaced_atomically() {
    let directory = TempDir::new().unwrap();
    let input = directory.path().join("a.md");
    fs::write(&input, "new\n").unwrap();
    let output = directory.path().join("a.html");
    fs::write(&output, "old").unwrap();
    let (html, _) = convert_path(&input, &output);
    assert!(html.contains("new"));
    let leftovers: Vec<_> = fs::read_dir(directory.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(leftovers.len(), 2, "{leftovers:?}");
}

#[test]
fn html_is_not_offered_for_other_families() {
    let directory = TempDir::new().unwrap();
    let input = directory.path().join("table.csv");
    fs::write(&input, "a,b\n1,2\n").unwrap();
    let options = options_for(OutputFormat::Html);
    let error = convert(&input, &directory.path().join("t.html"), &options, |_| {}).unwrap_err();
    assert_eq!(error.kind(), "unsupported-conversion");
}

#[test]
fn the_report_names_the_html_fidelity() {
    let directory = TempDir::new().unwrap();
    let input = directory.path().join("a.md");
    fs::write(&input, "x\n").unwrap();
    let options = options_for(OutputFormat::Html);
    let report = convert(&input, &directory.path().join("a.html"), &options, |_| {}).unwrap();
    assert_eq!(
        report.document.unwrap().fidelity,
        iqleb_core::DocumentConversionFidelity::HtmlSemanticReadable
    );
}

#[test]
fn docx_images_keep_their_bytes_in_html_files_and_on_stdout() {
    let directory = TempDir::new().unwrap();
    let input = write_image_docx(
        &directory.path().join("images.docx"),
        "Images",
        &SAMPLE_IMAGES,
    );
    let (written, _) = convert_path(&input, &directory.path().join("images.html"));
    let options = options_for(OutputFormat::Html);
    let mut piped = Vec::new();
    convert_to_writer(&input, &options, &mut piped, |_| {}).expect("stdout route");
    for html in [written, String::from_utf8(piped).unwrap()] {
        for uri in [
            "data:image/png;base64,iVBORw0KGgoAAQ==\"",
            "data:image/jpeg;base64,/9j/4AAQSkZJRg==\"",
            "data:image/gif;base64,R0lGODlhAQABAA==\"",
        ] {
            assert!(html.contains(uri), "{uri}: {html}");
        }
    }
}

#[test]
fn an_empty_docx_image_part_is_omitted_from_html_with_a_note() {
    let directory = TempDir::new().unwrap();
    let input = write_image_docx(
        &directory.path().join("images.docx"),
        "Images",
        &[("blank.png", b""), SAMPLE_IMAGES[0]],
    );
    let (html, diagnostics) = convert_path(&input, &directory.path().join("images.html"));
    assert_eq!(html.matches("data:image/").count(), 1, "{html}");
    assert!(html.contains("[image omitted: Photo 0]"), "{html}");
    assert_eq!(count_of(&diagnostics, "empty image"), 1);
    assert!(!diagnostics
        .iter()
        .any(|diagnostic| diagnostic.construct == "image"));
}

#[test]
fn a_docx_image_part_that_is_not_its_declared_type_is_omitted_from_html_with_a_note() {
    let directory = TempDir::new().unwrap();
    let input = write_image_docx(
        &directory.path().join("images.docx"),
        "Images",
        &[
            ("bad.png", &[0x5a; 500]),
            ("swapped.jpg", SAMPLE_IMAGES[0].1),
            SAMPLE_IMAGES[2],
        ],
    );
    let (html, diagnostics) = convert_path(&input, &directory.path().join("images.html"));
    assert_eq!(html.matches("data:image/").count(), 1, "{html}");
    assert!(html.contains("data:image/gif;base64,"), "{html}");
    assert!(html.contains("[image omitted: Photo 0]"), "{html}");
    assert!(html.contains("[image omitted: Photo 1]"), "{html}");
    assert_eq!(count_of(&diagnostics, "damaged image"), 2);
    let damaged = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.construct == "damaged image")
        .unwrap();
    assert_eq!(
        damaged.reason.as_ref().unwrap().id,
        "html-write-image-mismatched"
    );
    assert!(damaged.message.contains("not their declared type"));
}
