use super::support::*;
use crate::common::convert_to;
use iqleb_core::OutputFormat;
use tempfile::TempDir;

fn sample() -> (TempDir, std::path::PathBuf) {
    let dir = TempDir::new().expect("tempdir");
    let mut entries = book(&[
        "<h1>Chapter</h1><p>Hello <em>world</em>.</p><ul><li>one</li></ul><img src=\"p.png\" alt=\"pic\"/>",
        "<h1>Second</h1><p>More.</p>",
    ]);
    entries.push(entry("OEBPS/p.png", PNG));
    let path = write(dir.path(), "book.epub", &entries);
    (dir, path)
}

#[test]
fn converts_to_docx_markdown_and_plain_text() {
    let (_dir, path) = sample();
    let docx = convert_to(&path, OutputFormat::Docx);
    assert!(std::fs::read(&docx).expect("docx").starts_with(b"PK"));
    let markdown =
        std::fs::read_to_string(convert_to(&path, OutputFormat::Markdown)).expect("markdown");
    assert!(markdown.contains("# Chapter"), "{markdown}");
    assert!(markdown.contains("Hello *world*."), "{markdown}");
    assert!(markdown.contains("# Second"), "{markdown}");
    let text = std::fs::read_to_string(convert_to(&path, OutputFormat::PlainText)).expect("text");
    assert!(text.contains("Chapter"), "{text}");
    assert!(text.find("Chapter") < text.find("Second"));
}

#[test]
fn converts_to_html_with_the_same_content_and_diagnostics() {
    let (_dir, path) = sample();
    let html = std::fs::read_to_string(convert_to(&path, OutputFormat::Html)).expect("html");
    assert!(html.contains("<h1 dir=\"ltr\">Chapter</h1>"), "{html}");
    assert!(html.contains("Hello <em>world</em>."), "{html}");
    assert!(html.find("Chapter") < html.find("Second"));
    let output = path.with_extension("report.html");
    let options = iqleb_core::ConvertOptions {
        to: OutputFormat::Html,
        ..Default::default()
    };
    let report = iqleb_core::convert(&path, &output, &options, |_| {}).expect("convert");
    assert_eq!(
        report.document.expect("document report").fidelity,
        iqleb_core::DocumentConversionFidelity::HtmlSemanticReadable
    );
}

#[test]
fn inspect_reports_the_document_family_with_counts() {
    let (_dir, path) = sample();
    let info = crate::common::inspect(&path);
    assert_eq!(info.family, iqleb_core::Family::Document);
    assert_eq!(info.format, iqleb_core::InputFormat::Epub);
}

#[test]
fn list_items_convert_to_markdown_without_a_named_style_warning() {
    let dir = TempDir::new().expect("tempdir");
    let path = write(
        dir.path(),
        "list.epub",
        &book(&["<ul><li>a</li><li>b</li></ul>"]),
    );
    let output = path.with_extension("md");
    let options = iqleb_core::ConvertOptions {
        to: OutputFormat::Markdown,
        ..Default::default()
    };
    let report = iqleb_core::convert(&path, &output, &options, |_| {}).expect("convert");
    let constructs: Vec<_> = report
        .document
        .expect("document report")
        .diagnostics
        .into_iter()
        .map(|diagnostic| diagnostic.construct)
        .collect();
    assert!(
        !constructs
            .iter()
            .any(|name| name == "paragraph named style"),
        "{constructs:?}"
    );
}

#[test]
fn a_line_break_converts_to_markdown_as_a_reported_hard_break() {
    let dir = TempDir::new().expect("tempdir");
    let path = write(dir.path(), "br.epub", &book(&["<p>one<br/>two</p>"]));
    let output = path.with_extension("md");
    let options = iqleb_core::ConvertOptions {
        to: OutputFormat::Markdown,
        ..Default::default()
    };
    let report = iqleb_core::convert(&path, &output, &options, |_| {}).expect("convert");
    let constructs: Vec<_> = report
        .document
        .expect("document report")
        .diagnostics
        .into_iter()
        .map(|diagnostic| diagnostic.construct)
        .collect();
    assert!(
        constructs.iter().any(|name| name == "hard line break"),
        "{constructs:?}"
    );
}

#[test]
fn text_targets_stream_to_a_writer_but_docx_does_not() {
    let (_dir, path) = sample();
    for to in [OutputFormat::Markdown, OutputFormat::PlainText] {
        let options = iqleb_core::ConvertOptions {
            to,
            ..Default::default()
        };
        let mut written = Vec::new();
        iqleb_core::convert_to_writer(&path, &options, &mut written, |_| {}).expect("stream");
        let text = String::from_utf8(written).expect("utf-8");
        assert!(
            text.contains("Chapter") && text.contains("Second"),
            "{text}"
        );
        assert_eq!(text.contains("# Chapter"), to == OutputFormat::Markdown);
    }
    let options = iqleb_core::ConvertOptions {
        to: OutputFormat::Docx,
        ..Default::default()
    };
    iqleb_core::convert_to_writer(&path, &options, Vec::new(), |_| {}).unwrap_err();
}

#[test]
fn a_book_with_two_authors_names_both_in_word() {
    let dir = TempDir::new().expect("tempdir");
    let mut entries = book(&["<p>Text.</p>"]);
    let (manifest, spine) = chapter_manifest(1);
    let authors = "<dc:title>Two Authors</dc:title><dc:creator>Mira Invented</dc:creator><dc:creator>Tomas Imagined</dc:creator><dc:language>en</dc:language>";
    entries[1] = entry("OEBPS/content.opf", opf("3.0", authors, &manifest, &spine));
    let path = write(dir.path(), "two.epub", &entries);
    let docx = std::fs::File::open(convert_to(&path, OutputFormat::Docx)).expect("docx");
    let mut package = zip::ZipArchive::new(docx).expect("package");
    let part = package.by_name("docProps/core.xml").expect("properties");
    let properties = std::io::read_to_string(part).expect("properties text");
    assert!(
        properties.contains("<dc:creator>Mira Invented; Tomas Imagined</dc:creator>"),
        "{properties}"
    );
}
