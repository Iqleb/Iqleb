use std::path::Path;

use iqleb_core::{
    convert_to_writer_with_cancellation, convert_with_cancellation, ConversionCancellation,
    ConvertOptions, OutputFormat,
};
use tempfile::TempDir;

use super::{converted, fixture_copy, run, sweep_offered, Destination, Refusals};

fn check(input: &Path) {
    check_with(input, &[]);
}

fn check_with(input: &Path, first_progress_after_rename: &[OutputFormat]) {
    let sweep = sweep_offered(input, &ConvertOptions::default(), Refusals::Allowed);
    assert_eq!(
        sweep.finished_despite_cancel,
        first_progress_after_rename,
        "{}",
        input.display()
    );
}

fn check_text(name: &str, body: &str) {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, body).unwrap();
    check(&path);
}

fn check_fixture(name: &str) {
    let dir = TempDir::new().unwrap();
    check(&fixture_copy(dir.path(), name));
}

fn markdown() -> String {
    (0..200)
        .map(|i| format!("# Heading {i}\n\nParagraph {i} with *emphasis*.\n\n"))
        .collect()
}

fn check_converted(to: OutputFormat) {
    let dir = TempDir::new().unwrap();
    check(&converted(dir.path(), "in.md", markdown().as_bytes(), to));
}

#[test]
fn markdown_routes_clean_up() {
    check_text("in.md", &markdown());
}

#[test]
fn html_routes_clean_up() {
    check_fixture("html/news-article.html");
}

#[test]
fn eml_routes_clean_up() {
    check_fixture("mail/gmail-alternative.eml");
}

#[test]
fn mbox_routes_clean_up() {
    check_fixture("mail/mboxrd.mbox");
}

#[test]
fn docx_routes_clean_up() {
    check_converted(OutputFormat::Docx);
}

#[test]
fn odt_routes_clean_up() {
    check_fixture("odt/libreoffice-report.odt");
}

#[test]
fn epub_routes_clean_up() {
    check_converted(OutputFormat::Epub);
}

#[test]
fn pdf_routes_clean_up() {
    check_fixture("pdf/representative.pdf");
}

#[test]
fn pdf_with_a_table_routes_clean_up() {
    let dir = TempDir::new().unwrap();
    check_with(
        &fixture_copy(dir.path(), "pdf/rectangular-table.pdf"),
        &[OutputFormat::Xlsx, OutputFormat::Ods],
    );
}

#[test]
fn pptx_routes_clean_up() {
    check_fixture("pptx/libreoffice-export.pptx");
}

#[test]
fn odp_routes_clean_up() {
    check_fixture("odp/libreoffice-multi-slide.odp");
}

#[test]
fn rtf_routes_clean_up() {
    check_text("in.rtf", "{\\rtf1\\ansi Hello\\par World\\par}");
}

#[test]
fn asciidoc_routes_clean_up() {
    check_fixture("markup/book-chapter.adoc");
}

#[test]
fn rst_routes_clean_up() {
    check_fixture("markup/python-project-docs.rst");
}

#[test]
fn fb2_routes_clean_up() {
    check_fixture("fb2/gutenberg-alice.fb2");
}

#[test]
fn notebook_routes_clean_up() {
    check_fixture("notebook/data-analysis.ipynb");
}

#[test]
fn cancelling_from_progress_keeps_the_destination_of_single_shot_document_routes() {
    let dir = TempDir::new().unwrap();
    let input = dir.path().join("in.md");
    std::fs::write(&input, markdown()).unwrap();
    let sweep = sweep_offered(&input, &ConvertOptions::default(), Refusals::Forbidden);
    assert_eq!(sweep.finished_despite_cancel, Vec::new());
}

#[test]
fn a_pdf_cancelled_right_before_its_result_is_written_keeps_the_destination() {
    let dir = TempDir::new().unwrap();
    let input = fixture_copy(dir.path(), "pdf/representative.pdf");
    for to in [
        OutputFormat::Markdown,
        OutputFormat::Html,
        OutputFormat::PlainText,
    ] {
        let options = ConvertOptions {
            to,
            ..ConvertOptions::default()
        };
        let (whole, ticks) = run(&input, &Destination::new(to, false), &options, false, false);
        whole.unwrap();
        let destination = Destination::new(to, true);
        let cancellation = ConversionCancellation::new();
        let from_callback = cancellation.clone();
        let mut seen = 0;
        let result =
            convert_with_cancellation(&input, &destination.path, &options, &cancellation, |_| {
                seen += 1;
                if seen == ticks - 1 {
                    from_callback.cancel();
                }
            });
        assert_eq!(result.unwrap_err().kind(), "cancelled", "{to:?}");
        destination.assert_untouched(&format!("pdf to {to:?}"));
    }
}

#[test]
fn cancelling_from_progress_writes_nothing_to_standard_output() {
    let dir = TempDir::new().unwrap();
    let note = dir.path().join("in.md");
    std::fs::write(&note, markdown()).unwrap();
    let page = fixture_copy(dir.path(), "html/news-article.html");
    let mail = fixture_copy(dir.path(), "mail/gmail-alternative.eml");
    let markup = fixture_copy(dir.path(), "markup/python-project-docs.rst");
    for (input, to) in [
        (&note, OutputFormat::PlainText),
        (&note, OutputFormat::Html),
        (&page, OutputFormat::Markdown),
        (&mail, OutputFormat::Markdown),
        (&markup, OutputFormat::Html),
    ] {
        let options = ConvertOptions {
            to,
            ..ConvertOptions::default()
        };
        let cancellation = ConversionCancellation::new();
        let from_callback = cancellation.clone();
        let mut written = Vec::new();
        let result = convert_to_writer_with_cancellation(
            input,
            &options,
            &mut written,
            &cancellation,
            |_| from_callback.cancel(),
        );
        let route = format!("{} to {to:?}", input.display());
        assert_eq!(result.unwrap_err().kind(), "cancelled", "{route}");
        assert!(written.is_empty(), "{route}");
    }
}
