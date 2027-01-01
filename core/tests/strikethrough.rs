use super::docx_import_support::{body_document, document_parts, fixture};
use crate::common::{self, packages::zip_part};
use iqleb_core::rich_content::{
    read_docx, read_markdown, read_rtf_bytes, write_docx, write_markdown, write_plain_text,
    Document, DocumentBlock, Paragraph, Run, TextStyle,
};

fn first_paragraph(document: &Document) -> &Paragraph {
    match &document.sections[0].blocks[0] {
        DocumentBlock::Paragraph(paragraph) => paragraph,
        other => panic!("unexpected block {other:?}"),
    }
}

fn struck(paragraph: &Paragraph) -> Vec<(&str, bool)> {
    paragraph
        .runs
        .iter()
        .map(|run| (run.text.as_str(), run.style.strikethrough))
        .collect()
}

fn run(text: &str, bold: bool, strikethrough: bool) -> Run {
    Run {
        text: text.into(),
        style: TextStyle {
            bold,
            strikethrough,
            ..TextStyle::default()
        },
        ..Run::default()
    }
}

fn document_of(runs: Vec<Run>) -> Document {
    common::rich::document_of(vec![DocumentBlock::Paragraph(Paragraph {
        runs,
        ..Paragraph::default()
    })])
}

fn docx_run(properties: &str, text: &str) -> String {
    format!("<w:r><w:rPr>{properties}</w:rPr><w:t>{text}</w:t></w:r>")
}

#[test]
fn markdown_reader_carries_gfm_strikethrough_without_a_diagnostic() {
    let report = read_markdown("keep ~~gone~~ and **~~both~~**\n").expect("markdown reads");
    let paragraph = first_paragraph(&report.document);
    assert_eq!(
        struck(paragraph),
        [
            ("keep ", false),
            ("gone", true),
            (" and ", false),
            ("both", true)
        ]
    );
    assert!(paragraph.runs[3].style.bold);
    assert!(report
        .document
        .diagnostics
        .iter()
        .all(|diagnostic| diagnostic.construct != "strikethrough"));
}

#[test]
fn markdown_writer_wraps_struck_runs_and_round_trips() {
    let document = document_of(vec![
        run("keep ", false, false),
        run("gone", false, true),
        run(" and ", false, false),
        run("both", true, true),
    ]);
    let markdown = write_markdown(&document).expect("write").markdown;
    assert_eq!(markdown, "keep ~~gone~~ and ~~**both**~~\n");
    let reread = read_markdown(&markdown).expect("re-read").document;
    assert_eq!(
        first_paragraph(&reread).runs,
        first_paragraph(&document).runs
    );
}

#[test]
fn markdown_writer_separates_touching_struck_runs() {
    let document = document_of(vec![run("a", false, true), run("b", true, true)]);
    let markdown = write_markdown(&document).expect("write").markdown;
    assert_eq!(markdown, "~~a~~<!---->~~**b**~~\n");
    let reread = read_markdown(&markdown).expect("re-read").document;
    assert_eq!(struck(first_paragraph(&reread)), [("a", true), ("b", true)]);
}

#[test]
fn markdown_writer_keeps_strikethrough_around_code_spans() {
    let mut code = run("x", false, true);
    code.style.name = Some("code".into());
    let document = document_of(vec![run("a ", false, true), code]);
    let markdown = write_markdown(&document).expect("write").markdown;
    let reread = read_markdown(&markdown).expect("re-read").document;
    assert!(first_paragraph(&reread)
        .runs
        .iter()
        .all(|run| run.style.strikethrough));
}

#[test]
fn docx_reader_carries_strike_and_double_strike() {
    let body = format!(
        "<w:p>{}{}{}{}</w:p>",
        docx_run("<w:strike/>", "a"),
        docx_run("<w:dstrike/>", "b"),
        docx_run(r#"<w:strike w:val="0"/>"#, "c"),
        docx_run("", "d"),
    );
    let (_temp, path) = fixture(&document_parts(&body_document(&body)));
    let report = read_docx(&path).expect("DOCX imports");
    assert_eq!(
        struck(first_paragraph(&report.document)),
        [("a", true), ("b", true), ("c", false), ("d", false)]
    );
    assert!(report.document.diagnostics.is_empty());
}

#[test]
fn docx_writer_emits_strike_and_the_reader_restores_it() {
    let document = document_of(vec![run("plain ", false, false), run("gone", true, true)]);
    let directory = tempfile::tempdir().expect("output directory");
    let output = directory.path().join("strike.docx");
    write_docx(&document, &output).expect("write");
    let xml = zip_part(&output, "word/document.xml");
    assert_eq!(xml.matches("<w:strike/>").count(), 1, "{xml}");
    let reread = read_docx(&output).expect("reopen").document;
    assert_eq!(
        first_paragraph(&reread).runs,
        first_paragraph(&document).runs
    );
}

#[test]
fn rtf_reader_carries_strike_and_striked_and_does_not_count_them() {
    let source = br"{\rtf1\ansi\deff0{\fonttbl{\f0 Arial;}}\pard a {\strike b} {\striked1 c} {\strike0 d}\par}";
    let report = read_rtf_bytes(source).expect("RTF reads");
    let paragraph = first_paragraph(&report.document);
    let flags: Vec<_> = paragraph
        .runs
        .iter()
        .filter(|run| !run.text.trim().is_empty())
        .map(|run| (run.text.trim(), run.style.strikethrough))
        .collect();
    assert_eq!(
        flags,
        [("a", false), ("b", true), ("c", true), ("d", false)]
    );
    assert!(report
        .document
        .diagnostics
        .iter()
        .all(|diagnostic| diagnostic.construct != "text formatting"));
}

#[test]
fn plain_text_stays_flattened() {
    let document = document_of(vec![run("keep ", false, false), run("gone", false, true)]);
    let text = write_plain_text(&document).expect("write").text;
    assert_eq!(text.trim_end(), "keep gone");
}
