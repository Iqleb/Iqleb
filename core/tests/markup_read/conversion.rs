use iqleb_core::rich_content::{read_docx, DocumentBlock, TextDirection};
use iqleb_core::{
    allowed_outputs, convert, convert_to_writer, convert_with_cancellation, default_output_format,
    default_output_path, inspect, ConversionCancellation, ConvertOptions,
    DocumentConversionFidelity, Family, InputFormat, IqlebError, OutputFormat,
};
use std::fs;
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("markup")
        .join(name)
}

fn options(to: OutputFormat) -> ConvertOptions {
    ConvertOptions {
        to,
        ..ConvertOptions::default()
    }
}

fn converted_text(name: &str, to: OutputFormat) -> (String, iqleb_core::ConvertReport) {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join(name);
    fs::copy(fixture(name), &source).unwrap();
    let output = directory.path().join(format!("out.{}", to.extension()));
    let report = convert(&source, &output, &options(to), |_| {}).unwrap();
    (fs::read_to_string(&output).unwrap(), report)
}

fn count(report: &iqleb_core::ConvertReport, construct: &str) -> usize {
    let diagnostics = &report.document.as_ref().unwrap().diagnostics;
    let message = &diagnostics
        .iter()
        .find(|diagnostic| diagnostic.construct == construct)
        .unwrap_or_else(|| panic!("no {construct}: {diagnostics:?}"))
        .message;
    message
        .rsplit(' ')
        .next()
        .and_then(|tail| tail.trim_end_matches('.').parse().ok())
        .unwrap()
}

#[test]
fn both_formats_are_beta_document_inputs_with_a_docx_default() {
    for (extension, format) in [
        ("adoc", InputFormat::Asciidoc),
        ("asciidoc", InputFormat::Asciidoc),
        ("rst", InputFormat::Rst),
    ] {
        assert_eq!(InputFormat::from_extension(extension), Some(format));
        assert_eq!(format.family(), Family::Document);
        assert_eq!(default_output_format(format), OutputFormat::Docx);
        assert_eq!(
            allowed_outputs(format),
            &[
                OutputFormat::Docx,
                OutputFormat::Markdown,
                OutputFormat::PlainText,
                OutputFormat::Html
            ]
        );
    }
    assert_eq!(
        default_output_path(Path::new("docs/guide.v2.rst"), OutputFormat::Docx),
        PathBuf::from("docs/guide.v2.docx")
    );
}

#[test]
fn the_sphinx_page_converts_to_markdown_with_counted_losses() {
    let (markdown, report) = converted_text("python-project-docs.rst", OutputFormat::Markdown);
    for expected in [
        "# Frobnicator",
        "## Installation",
        "### Quick start",
        "#### Options",
        "Install the package with pip:",
        "[project page](<https://example.org/frobnicator>)",
        "**Note:**",
        "**Warning:**",
        "| Option | Default | Meaning |",
        "| strict | False | Raise on unknown fields |",
        "| `info` | Normal |",
        "**Term**",
        "*nested emphasis*",
        "- Second item with a footnote \\[1\\]\n",
        "`e^{i\\pi} + 1 = 0`",
        "**convert(widget, \\*, strict=False)**",
        "Convert a widget.",
        "\\[1\\] Footnotes are kept as plain paragraphs.",
    ] {
        assert!(
            markdown.contains(expected),
            "missing {expected:?} in\n{markdown}"
        );
    }
    for forbidden in [
        "window.alert",
        "toctree",
        "automodule",
        "basic.py",
        "README",
    ] {
        assert!(
            !markdown.contains(forbidden),
            "{forbidden} leaked into\n{markdown}"
        );
    }
    assert_eq!(count(&report, "include directive"), 1);
    assert_eq!(count(&report, "raw output block"), 1);
    assert_eq!(count(&report, "macro or directive"), 3);
    assert_eq!(count(&report, "math"), 1);
    assert_eq!(report.rows, 0);
    assert_eq!(
        report.document.unwrap().fidelity,
        DocumentConversionFidelity::MarkdownSemanticEditable
    );
}

#[test]
fn the_book_chapter_converts_to_plain_text_with_counted_losses() {
    let (text, report) = converted_text("book-chapter.adoc", OutputFormat::PlainText);
    for expected in [
        "The Little Book of Gadgets",
        "Chapter 1: Getting Started",
        "Assembly",
        "Gadgets are small, useful and occasionally surprising.",
        "See the assembly section and the gadget site.",
        "Note: Read the safety notes before you begin.",
        "Parts list",
        "Part | Purpose",
        "Frame | Holds everything together",
        "1. Lay out the parts.",
        "def crank(turns):  # <1>",
        "<1> The function name.",
        "Tip:",
        "— Ada Example, The Gadget Papers",
        "CPU",
        "sqrt(4) = 2",
        "Alice -> Bob: Hello",
        "[image: A brass gear]",
        "This line is only for the PDF backend.",
        "{revnumber}",
        "Chapter 2: Going Further",
    ] {
        assert!(text.contains(expected), "missing {expected:?} in\n{text}");
    }
    for forbidden in ["steal()", "demo.mp4", "preface"] {
        assert!(!text.contains(forbidden), "{forbidden} leaked into\n{text}");
    }
    assert_eq!(count(&report, "include directive"), 1);
    assert_eq!(count(&report, "raw output block"), 1);
    assert_eq!(count(&report, "macro or directive"), 1);
    assert_eq!(count(&report, "image"), 1);
    assert_eq!(count(&report, "conditional directive"), 2);
    assert_eq!(count(&report, "callout"), 4);
    assert_eq!(count(&report, "diagram"), 1);
    assert_eq!(
        report.document.unwrap().fidelity,
        DocumentConversionFidelity::PlainTextFlattened
    );
}

#[test]
fn the_documentation_fixtures_convert_to_docx_and_reopen() {
    for (name, headings) in [
        ("python-project-docs.rst", 5),
        ("book-chapter.adoc", 4),
        ("arabic-guide.rst", 2),
        ("arabic-guide.adoc", 2),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join(name);
        fs::copy(fixture(name), &source).unwrap();
        let output = directory.path().join("out.docx");
        let report = convert(&source, &output, &options(OutputFormat::Docx), |_| {}).unwrap();
        assert_eq!(report.output_bytes, fs::metadata(&output).unwrap().len());
        assert_eq!(
            report.document.as_ref().unwrap().fidelity,
            DocumentConversionFidelity::MarkdownSemanticEditable
        );
        let reopened = read_docx(&output).unwrap().document;
        let found = reopened.sections[0]
            .blocks
            .iter()
            .filter(
                |block| matches!(block, DocumentBlock::Paragraph(p) if p.style.heading.is_some()),
            )
            .count();
        assert_eq!(found, headings, "{name}");
    }
}

#[test]
fn arabic_documents_keep_order_and_direction_in_every_output() {
    for name in ["arabic-guide.rst", "arabic-guide.adoc"] {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join(name);
        fs::copy(fixture(name), &source).unwrap();
        let output = directory.path().join("out.docx");
        convert(&source, &output, &options(OutputFormat::Docx), |_| {}).unwrap();
        let reopened = read_docx(&output).unwrap().document;
        let blocks = &reopened.sections[0].blocks;
        let DocumentBlock::Paragraph(title) = &blocks[0] else {
            panic!("title expected");
        };
        assert_eq!(title.runs[0].text, "دليل المستخدم");
        assert_eq!(title.style.direction, TextDirection::RightToLeft);
        let directions: Vec<_> = blocks
            .iter()
            .filter_map(|block| match block {
                DocumentBlock::Paragraph(paragraph) => Some((
                    paragraph.runs[0].text.starts_with("Note:"),
                    paragraph.style.direction,
                )),
                _ => None,
            })
            .collect();
        assert_eq!(
            directions.last(),
            Some(&(false, TextDirection::LeftToRight))
        );
        assert!(directions[..directions.len() - 1]
            .iter()
            .all(|(label, direction)| *label || *direction == TextDirection::RightToLeft));

        let (text, _) = converted_text(name, OutputFormat::PlainText);
        assert!(text.starts_with("دليل المستخدم\n\n"), "{text}");
        assert!(text.contains("English text inside an Arabic document stays in logical order."));
        assert!(text.contains("• الخطوة الأولى: نزّل الحزمة"));
    }
}

#[test]
fn includes_and_raw_blocks_read_no_other_file() {
    let directory = tempfile::tempdir().unwrap();
    let secret = directory.path().join("secret.txt");
    fs::write(&secret, "SECRET-FILE-CONTENT").unwrap();
    for (name, text) in [
        (
            "guide.adoc",
            format!(
                "include::{0}[]\n\n++++\n<b>raw</b>\n++++\n\nkept\n",
                secret.display()
            ),
        ),
        (
            "guide.rst",
            format!(
                ".. include:: {0}\n\n.. raw:: html\n\n   <b>raw</b>\n\nkept\n",
                secret.display()
            ),
        ),
    ] {
        let source = directory.path().join(name);
        fs::write(&source, text).unwrap();
        let output = directory.path().join(format!("{name}.txt"));
        let report = convert(&source, &output, &options(OutputFormat::PlainText), |_| {}).unwrap();
        let written = fs::read_to_string(&output).unwrap();
        assert_eq!(written.trim_end(), "kept");
        assert_eq!(count(&report, "include directive"), 1);
        assert_eq!(count(&report, "raw output block"), 1);
    }
}

#[test]
fn inspect_reports_the_document_and_its_warnings() {
    let inspection = inspect(&fixture("book-chapter.adoc"), None).unwrap();
    assert_eq!(inspection.format, InputFormat::Asciidoc);
    assert_eq!(inspection.family, Family::Document);
    let document = inspection.document.unwrap();
    assert_eq!(document.headings, 4);
    assert_eq!(document.tables, 1);
    assert!(document
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.construct == "include directive"));
}

#[test]
fn text_streams_to_a_writer_but_docx_does_not() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("note.rst");
    fs::write(&source, "Title\n=====\n\ntext\n").unwrap();
    for (to, expected) in [
        (OutputFormat::PlainText, "Title\n\ntext\n"),
        (OutputFormat::Markdown, "# Title\n\ntext\n"),
    ] {
        let mut written = Vec::new();
        convert_to_writer(&source, &options(to), &mut written, |_| {}).unwrap();
        assert_eq!(String::from_utf8(written).unwrap(), expected);
    }
    let error =
        convert_to_writer(&source, &options(OutputFormat::Docx), Vec::new(), |_| {}).unwrap_err();
    assert!(
        matches!(error, IqlebError::UnsupportedStreamingOutput { .. }),
        "{error:?}"
    );
}

#[test]
fn unsupported_targets_and_compressed_names_are_refused() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("note.adoc");
    fs::write(&source, "text\n").unwrap();
    let error = convert(
        &source,
        &directory.path().join("note.parquet"),
        &options(OutputFormat::Parquet),
        |_| {},
    )
    .unwrap_err();
    assert!(
        matches!(error, IqlebError::UnsupportedConversion { .. }),
        "{error:?}"
    );
    let packed = directory.path().join("note.rst.gz");
    fs::write(&packed, "text\n").unwrap();
    assert!(convert(
        &packed,
        &directory.path().join("note.docx"),
        &options(OutputFormat::Docx),
        |_| {}
    )
    .is_err());
}

#[test]
fn an_empty_file_is_an_empty_document() {
    let directory = tempfile::tempdir().unwrap();
    for name in ["empty.adoc", "empty.rst"] {
        let source = directory.path().join(name);
        fs::write(&source, "").unwrap();
        let output = directory.path().join(format!("{name}.txt"));
        convert(&source, &output, &options(OutputFormat::PlainText), |_| {}).unwrap();
        assert_eq!(fs::read_to_string(&output).unwrap(), "");
    }
}

#[test]
fn invalid_utf8_and_oversized_nesting_refuse_without_output() {
    let directory = tempfile::tempdir().unwrap();
    let bad = directory.path().join("bad.adoc");
    fs::write(&bad, b"ok\n\xFF\n").unwrap();
    let output = directory.path().join("bad.docx");
    let error = convert(&bad, &output, &options(OutputFormat::Docx), |_| {}).unwrap_err();
    assert!(
        matches!(
            error,
            IqlebError::DocumentRefused {
                code: "invalid-utf8",
                stage: "asciidoc-read",
                ..
            }
        ),
        "{error:?}"
    );
    assert!(!output.exists());

    let deep = directory.path().join("deep.rst");
    fs::write(&deep, format!("{}x\n", "- ".repeat(100))).unwrap();
    let output = directory.path().join("deep.docx");
    let error = convert(&deep, &output, &options(OutputFormat::Docx), |_| {}).unwrap_err();
    assert!(
        matches!(
            error,
            IqlebError::DocumentRefused {
                code: "limit-exceeded",
                stage: "rst-read",
                ..
            }
        ),
        "{error:?}"
    );
    assert!(!output.exists());
}

#[test]
fn a_cancelled_conversion_writes_nothing() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("big.adoc");
    fs::write(&source, "a\n\n".repeat(20_000)).unwrap();
    let output = directory.path().join("big.docx");
    let cancellation = ConversionCancellation::new();
    cancellation.cancel();
    let error = convert_with_cancellation(
        &source,
        &output,
        &options(OutputFormat::Docx),
        &cancellation,
        |_| {},
    )
    .unwrap_err();
    assert!(matches!(error, IqlebError::Cancelled { .. }), "{error:?}");
    assert!(!output.exists());
}

#[test]
fn the_book_chapter_round_trips_through_markdown_with_digits_for_letter_markers() {
    let (direct, _) = converted_text("book-chapter.adoc", OutputFormat::PlainText);
    let (markdown, report) = converted_text("book-chapter.adoc", OutputFormat::Markdown);
    assert_eq!(
        report.document.unwrap().fidelity,
        DocumentConversionFidelity::MarkdownSemanticEditable
    );
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("chapter.md");
    fs::write(&source, &markdown).unwrap();
    let output = directory.path().join("chapter.txt");
    convert(&source, &output, &options(OutputFormat::PlainText), |_| {}).unwrap();
    let numbered = direct.replace("  a. ", "  1. ").replace("  b. ", "  2. ");
    assert_ne!(numbered, direct);
    assert_eq!(fs::read_to_string(&output).unwrap(), numbered);
}

#[test]
fn a_table_with_an_empty_cell_converts_to_docx() {
    for (name, text, cells) in [
        ("empty.adoc", "|===\n|a |\n|===\n", 2),
        ("empty.rst", ".. csv-table::\n\n   a,,c\n", 3),
        ("short.rst", ".. csv-table::\n\n   a,b,c\n   d\n", 6),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join(name);
        fs::write(&source, text).unwrap();
        let output = directory.path().join("out.docx");
        convert(&source, &output, &options(OutputFormat::Docx), |_| {}).unwrap();
        let xml = crate::common::packages::zip_part(&output, "word/document.xml");
        assert_eq!(xml.matches("<w:tc>").count(), cells, "{name}");
        for cell in xml.split("<w:tc>").skip(1) {
            let cell = cell.split("</w:tc>").next().unwrap();
            assert!(
                cell.contains("<w:p/>") || cell.contains("</w:p>"),
                "{name}: {cell}"
            );
        }
        let reopened = read_docx(&output).unwrap().document;
        let found: usize = crate::common::rich::tables(&reopened)
            .iter()
            .flat_map(|table| &table.rows)
            .map(|row| row.cells.len())
            .sum();
        assert_eq!(found, cells, "{name}");
    }
}
