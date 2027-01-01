use crate::common::options::options_for;
use crate::common::write_file;
use crate::rtf_support::fixture;

use iqleb_core::rich_content::read_docx_for_text;
use iqleb_core::{convert, InputFormat, IqlebError, OutputFormat};

fn run(name: &str, to: OutputFormat) -> (tempfile::TempDir, std::path::PathBuf) {
    let directory = tempfile::tempdir().unwrap();
    let input = write_file(directory.path(), &format!("{name}.rtf"), fixture(name));
    let output = directory.path().join(format!("out.{}", to.extension()));
    let options = options_for(to);
    convert(&input, &output, &options, |_| {}).expect("the RTF converts");
    (directory, output)
}

#[test]
fn rtf_converts_to_docx_with_headings_lists_tables_and_images() {
    let (_directory, output) = run("word_styles_lists", OutputFormat::Docx);
    let document = read_docx_for_text(&output)
        .expect("DOCX reads back")
        .document;
    let headings = document.sections[0]
        .blocks
        .iter()
        .filter(|block| matches!(block, iqleb_core::rich_content::DocumentBlock::Paragraph(p) if p.style.heading.is_some()))
        .count();
    assert_eq!(headings, 2);
    let (_directory, output) = run("table", OutputFormat::Docx);
    assert!(std::fs::metadata(output).unwrap().len() > 0);
    let (_directory, output) = run("images", OutputFormat::Docx);
    assert!(std::fs::metadata(output).unwrap().len() > 0);
}

#[test]
fn rtf_converts_to_markdown() {
    let (_directory, output) = run("word_styles_lists", OutputFormat::Markdown);
    let markdown = std::fs::read_to_string(output).unwrap();
    assert!(markdown.contains("# Main heading"), "{markdown}");
    assert!(markdown.contains("## Sub heading"), "{markdown}");
    assert!(markdown.contains("Bullet one"), "{markdown}");
    let (_directory, output) = run("hyperlinks", OutputFormat::Markdown);
    let markdown = std::fs::read_to_string(output).unwrap();
    assert!(
        markdown.contains("[the site](<https://example.com/page?a=1>)"),
        "{markdown}"
    );
    assert!(!markdown.contains("javascript"), "{markdown}");
}

#[test]
fn rtf_converts_to_plain_text() {
    let (_directory, output) = run("arabic", OutputFormat::PlainText);
    let text = std::fs::read_to_string(output).unwrap();
    assert!(
        text.contains("\u{645}\u{631}\u{62d}\u{628}\u{627}"),
        "{text}"
    );
    assert!(text.contains("Mixed"), "{text}");
}

#[test]
fn a_refused_rtf_leaves_no_output_and_names_the_stage() {
    let directory = tempfile::tempdir().unwrap();
    let input = write_file(directory.path(), "cut.rtf", fixture("truncated"));
    let output = directory.path().join("out.docx");
    let options = options_for(OutputFormat::Docx);
    let error = convert(&input, &output, &options, |_| {}).expect_err("refused");
    match error {
        IqlebError::DocumentRefused { code, stage, .. } => {
            assert_eq!((code, stage), ("malformed", "rtf-read"));
        }
        other => panic!("{other:?}"),
    }
    assert!(!output.exists());
}

#[test]
fn rtf_has_no_html_or_rtf_target() {
    let directory = tempfile::tempdir().unwrap();
    let input = write_file(directory.path(), "a.rtf", fixture("minimal"));
    let output = directory.path().join("out.csv");
    let options = options_for(OutputFormat::Csv);
    let error = convert(&input, &output, &options, |_| {}).expect_err("not offered");
    assert!(matches!(
        error,
        IqlebError::UnsupportedConversion {
            from: InputFormat::Rtf,
            ..
        }
    ));
}

#[test]
fn inspecting_an_rtf_reports_a_document_summary() {
    let directory = tempfile::tempdir().unwrap();
    let input = write_file(directory.path(), "links.rtf", fixture("hyperlinks"));
    let inspection = iqleb_core::inspect(&input, None).expect("RTF inspection");
    assert_eq!(inspection.format, InputFormat::Rtf);
    let document = inspection.document.expect("document summary");
    assert!(document.text_preview.contains("the site"), "{document:?}");
}
