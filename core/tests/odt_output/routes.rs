use std::fs;
use std::path::{Path, PathBuf};

use super::support::*;
use crate::common::options::options_for;
use iqleb_core::rich_content::{read_odt, write_docx, HeadingLevel};
use iqleb_core::{convert, ConvertReport, InputFormat, OutputFormat};
use tempfile::TempDir;

fn run(input: &Path, to: OutputFormat) -> Result<(PathBuf, ConvertReport), iqleb_core::IqlebError> {
    let extension = match to {
        OutputFormat::Markdown => "md",
        OutputFormat::PlainText => "txt",
        OutputFormat::Docx => "docx",
        OutputFormat::Odt => "odt",
        _ => unreachable!("unused target"),
    };
    let output = input.with_extension(format!("converted.{extension}"));
    let options = options_for(to);
    convert(input, &output, &options, |_| {}).map(|report| (output, report))
}

fn odt_from_markdown(directory: &TempDir, source: &str) -> PathBuf {
    let input = directory.path().join("source.md");
    fs::write(&input, source).unwrap();
    run(&input, OutputFormat::Odt)
        .expect("Markdown converts to ODT")
        .0
}

#[test]
fn markdown_converts_to_an_odt_that_reopens() {
    let directory = TempDir::new().unwrap();
    let output = odt_from_markdown(
        &directory,
        "# Title\n\nSome **bold** text and a [link](https://example.com).\n\n- one\n- two\n\n1. first\n2. second\n\n| A | B |\n|---|---|\n| 1 | 2 |\n",
    );
    let document = read_odt(&output).expect("reopens").document;
    let paragraphs = paragraphs(&document);
    assert_eq!(paragraphs[0].style.heading, Some(HeadingLevel::Level1));
    assert_eq!(text(paragraphs[1]), "Some bold text and a link.");
    assert!(paragraphs[1].runs.iter().any(|run| run.style.bold));
    assert!(paragraphs[1].runs.iter().any(|run| run
        .link
        .as_ref()
        .is_some_and(|link| link.target == "https://example.com")));
    assert_eq!(paragraphs.iter().filter(|p| p.list.is_some()).count(), 4);
    assert!(blocks(&document)
        .iter()
        .any(|block| matches!(block, iqleb_core::rich_content::DocumentBlock::Table(_))));
}

#[test]
fn odt_converts_to_markdown_plain_text_and_docx() {
    let directory = TempDir::new().unwrap();
    let odt = odt_from_markdown(&directory, "# Heading\n\nBody *text* here.\n\n- a\n- b\n");
    let (markdown, _) = run(&odt, OutputFormat::Markdown).expect("ODT to Markdown");
    let markdown = fs::read_to_string(markdown).unwrap();
    assert!(markdown.contains("# Heading"), "{markdown}");
    assert!(markdown.contains("Body *text* here."), "{markdown}");
    assert!(markdown.contains("- a"), "{markdown}");
    let (plain, _) = run(&odt, OutputFormat::PlainText).expect("ODT to text");
    let plain = fs::read_to_string(plain).unwrap();
    assert!(
        plain.contains("Heading") && plain.contains("Body text here."),
        "{plain}"
    );
    let (docx, _) = run(&odt, OutputFormat::Docx).expect("ODT to DOCX");
    let reread = iqleb_core::rich_content::read_docx(&docx)
        .expect("DOCX reopens")
        .document;
    assert!(texts(&reread).contains(&"Body text here.".to_owned()));
}

#[test]
fn docx_and_plain_text_convert_to_odt() {
    let directory = TempDir::new().unwrap();
    let docx = directory.path().join("source.docx");
    write_docx(
        &document(vec![
            iqleb_core::rich_content::DocumentBlock::Paragraph(heading(
                "Title",
                HeadingLevel::Level2,
            )),
            block("مرحبا بالعالم"),
        ]),
        &docx,
    )
    .unwrap();
    let (odt, _) = run(&docx, OutputFormat::Odt).expect("DOCX to ODT");
    let reopened = read_odt(&odt).unwrap().document;
    assert_eq!(texts(&reopened), ["Title", "مرحبا بالعالم"]);
    let txt = directory.path().join("notes.txt");
    fs::write(&txt, "first paragraph\n\nsecond paragraph\n").unwrap();
    let (odt, _) = run(&txt, OutputFormat::Odt).expect("text to ODT");
    assert_eq!(
        texts(&read_odt(&odt).unwrap().document),
        ["first paragraph", "second paragraph"]
    );
}

#[test]
fn the_report_carries_the_reader_and_writer_warnings() {
    let directory = TempDir::new().unwrap();
    let source = Package::odt_with_unsafe_link();
    let input = directory.path().join("unsafe.odt");
    fs::write(&input, source).unwrap();
    let (_, report) = run(&input, OutputFormat::Docx).expect("converts with a warning");
    let diagnostics = report.document.expect("document report").diagnostics;
    assert!(diagnostics
        .iter()
        .any(|diagnostic| diagnostic.construct == "link target"));
}

#[test]
fn repeated_conversions_produce_identical_bytes() {
    let directory = TempDir::new().unwrap();
    let first = fs::read(odt_from_markdown(&directory, "# T\n\nbody\n")).unwrap();
    let directory = TempDir::new().unwrap();
    let second = fs::read(odt_from_markdown(&directory, "# T\n\nbody\n")).unwrap();
    assert_eq!(first, second);
}

#[test]
fn an_existing_destination_survives_a_refused_conversion() {
    let directory = TempDir::new().unwrap();
    let input = odt_from_markdown(&directory, "# T\n");
    let output = directory.path().join("kept.odt");
    fs::write(&output, b"previous").unwrap();
    let options = options_for(OutputFormat::Odt);
    assert!(convert(&input, &output, &options, |_| {}).is_err());
    assert_eq!(fs::read(&output).unwrap(), b"previous");
}

#[test]
fn a_cancelled_conversion_leaves_no_output() {
    let directory = TempDir::new().unwrap();
    let input = directory.path().join("a.md");
    fs::write(&input, b"# T\n").unwrap();
    let output = directory.path().join("a.odt");
    let cancellation = iqleb_core::ConversionCancellation::new();
    cancellation.cancel();
    let options = options_for(OutputFormat::Odt);
    let error =
        iqleb_core::convert_with_cancellation(&input, &output, &options, &cancellation, |_| {})
            .unwrap_err();
    assert!(
        error.to_string().to_lowercase().contains("cancel"),
        "{error}"
    );
    assert!(!output.exists());
}

#[test]
fn odt_to_odt_and_unlisted_targets_are_refused() {
    let directory = TempDir::new().unwrap();
    let odt = odt_from_markdown(&directory, "# T\n");
    for to in [
        OutputFormat::Pdf,
        OutputFormat::Html,
        OutputFormat::Epub,
        OutputFormat::Odt,
    ] {
        let output = directory.path().join("x.out");
        let options = options_for(to);
        assert!(convert(&odt, &output, &options, |_| {}).is_err(), "{to:?}");
        assert!(!output.exists());
    }
}

#[test]
fn the_registry_lists_exactly_the_odt_routes() {
    let into_odt = [
        InputFormat::Docx,
        InputFormat::Markdown,
        InputFormat::PlainText,
    ];
    for extension in iqleb_formats::INPUT_EXTENSIONS {
        let format = InputFormat::from_extension(extension).unwrap();
        let listed = iqleb_formats::allowed_outputs(format).contains(&OutputFormat::Odt);
        assert_eq!(listed, into_odt.contains(&format), ".{extension}");
    }
    assert_eq!(
        iqleb_formats::allowed_outputs(InputFormat::Odt),
        &[
            OutputFormat::Docx,
            OutputFormat::Markdown,
            OutputFormat::PlainText
        ]
    );
    assert_eq!(OutputFormat::from_extension("odt"), Some(OutputFormat::Odt));
    assert_eq!(InputFormat::from_extension("ODT"), Some(InputFormat::Odt));
}

#[test]
fn a_docx_image_survives_the_conversion_to_odt() {
    let directory = TempDir::new().unwrap();
    let docx = directory.path().join("picture.docx");
    let image = iqleb_core::rich_content::Image {
        size: Some(iqleb_core::rich_content::CanvasSize {
            width_emu: 360_000,
            height_emu: 360_000,
        }),
        ..png_image("m1")
    };
    let mut source = image_document("image/png", PNG, image);
    source.sections[0].blocks.insert(0, block("caption"));
    write_docx(&source, &docx).unwrap();
    let (odt, report) = run(&docx, OutputFormat::Odt).expect("DOCX to ODT");
    let reopened = read_odt(&odt).unwrap().document;
    assert_eq!(reopened.media.len(), 1);
    assert_eq!(reopened.media.values().next().unwrap().bytes, PNG);
    assert!(report.document.unwrap().diagnostics.is_empty());
}
