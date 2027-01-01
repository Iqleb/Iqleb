use super::support::{convert_text, fixture, run, stage};
use iqleb_core::rich_content::{read_docx, DocumentBlock};
use iqleb_core::{
    allowed_outputs, default_output_format, default_output_path, inspect, Family, InputFormat,
    OutputFormat,
};
use std::path::{Path, PathBuf};

#[test]
fn html_is_a_document_input_with_three_targets_and_a_docx_default() {
    for extension in ["html", "htm"] {
        assert_eq!(
            InputFormat::from_extension(extension),
            Some(InputFormat::Html)
        );
    }
    assert_eq!(InputFormat::Html.family(), Family::Document);
    assert_eq!(
        allowed_outputs(InputFormat::Html),
        &[
            OutputFormat::Docx,
            OutputFormat::Markdown,
            OutputFormat::PlainText
        ]
    );
    assert_eq!(default_output_format(InputFormat::Html), OutputFormat::Docx);
    assert_eq!(
        default_output_path(Path::new("pages/saved.page.htm"), OutputFormat::Docx),
        PathBuf::from("pages/saved.page.docx")
    );
}

#[test]
fn a_news_article_converts_to_docx_and_reopens_with_its_structure() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = directory.path().join("article.html");
    std::fs::copy(fixture("news-article.html"), &input).expect("copy fixture");
    let output = directory.path().join("article.docx");
    let before = std::fs::read(&input).expect("source bytes");
    let report = run(&input, &output, OutputFormat::Docx).expect("conversion");
    assert_eq!(std::fs::read(&input).expect("source bytes"), before);
    assert!(report.document.expect("document report").diagnostics.len() >= 5);
    let reopened = read_docx(&output).expect("DOCX reopens").document;
    assert_eq!(
        reopened.metadata.title.as_deref(),
        Some("Council approves new riverside park | Daily Ledger")
    );
    let headings: Vec<_> = reopened.sections[0]
        .blocks
        .iter()
        .filter_map(|block| match block {
            DocumentBlock::Paragraph(p) if p.style.heading.is_some() => {
                Some(p.runs.iter().map(|r| r.text.as_str()).collect::<String>())
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        headings,
        [
            "Council approves new riverside park",
            "What the park will include"
        ]
    );
    let links = reopened.sections[0]
        .blocks
        .iter()
        .filter_map(|block| match block {
            DocumentBlock::Paragraph(p) => Some(p),
            _ => None,
        })
        .flat_map(|p| p.runs.iter())
        .filter(|run| run.link.is_some())
        .count();
    assert_eq!(links, 2);
}

#[test]
fn an_embedded_png_survives_into_the_docx() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let pixel = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";
    let input = stage(
        directory.path(),
        "pic.html",
        format!("<p>a</p><img src='data:image/png;base64,{pixel}' alt='Pixel'><p>b</p>"),
    );
    let output = directory.path().join("pic.docx");
    run(&input, &output, OutputFormat::Docx).expect("conversion");
    let reopened = read_docx(&output).expect("DOCX reopens").document;
    assert_eq!(reopened.media.len(), 1);
    assert_eq!(
        inspect(&input, None)
            .expect("inspect")
            .document
            .expect("document")
            .images,
        1
    );
}

#[test]
fn markdown_and_plain_text_targets_carry_the_page_text() {
    let markdown = convert_text("documentation-page.html", OutputFormat::Markdown);
    assert!(markdown.contains("Widget API"));
    assert!(markdown.contains("| **Name** | **Type** | **Default** |"));
    assert!(markdown.contains("use widget::Widget;"));
    let plain = convert_text("documentation-page.html", OutputFormat::PlainText);
    assert!(plain.contains("Widget API\n\nCreate a widget with Widget::new"));
    assert!(plain.contains("1. Add the crate to Cargo.toml."));
    assert!(plain.contains("Name | Type | Default"));
    assert!(plain.contains("let w = Widget::new(3);"));
}

#[test]
fn arabic_pages_keep_reading_order_and_direction_through_every_target() {
    let plain = convert_text("arabic-rtl.html", OutputFormat::PlainText);
    let heading = plain.find("تقرير المبيعات الشهري").expect("heading");
    let revenue = plain
        .find("Revenue grew by 12%")
        .expect("english paragraph");
    let table = plain.find("الرياض | ٤٥٠٠٠").expect("table row");
    assert!(heading < revenue && revenue < table, "{plain}");
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = directory.path().join("rtl.html");
    std::fs::copy(fixture("arabic-rtl.html"), &input).expect("copy fixture");
    let output = directory.path().join("rtl.docx");
    run(&input, &output, OutputFormat::Docx).expect("conversion");
    let reopened = read_docx(&output).expect("DOCX reopens").document;
    let first = match &reopened.sections[0].blocks[0] {
        DocumentBlock::Paragraph(paragraph) => paragraph,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        first.style.direction,
        iqleb_core::rich_content::TextDirection::RightToLeft
    );
}

#[test]
fn an_htm_page_in_windows_1256_converts_through_the_registered_route() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = directory.path().join("news.htm");
    std::fs::copy(fixture("arabic-windows-1256.html"), &input).expect("copy fixture");
    let output = directory.path().join("news.txt");
    run(&input, &output, OutputFormat::PlainText).expect("conversion");
    assert_eq!(
        std::fs::read_to_string(&output).expect("text"),
        "أخبار اليوم\n\nمرحبا بكم في موقعنا، نتمنى لكم قراءة ممتعة.\n"
    );
}

#[test]
fn list_spacing_is_not_reported_as_a_lost_named_style_in_markdown() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let input = stage(
        directory.path(),
        "list.html",
        "<ul><li>a<li>b</ul><p>after</p>",
    );
    let output = directory.path().join("list.md");
    let report = run(&input, &output, OutputFormat::Markdown).expect("conversion");
    let diagnostics = report.document.expect("document report").diagnostics;
    assert!(
        !diagnostics
            .iter()
            .any(|diagnostic| diagnostic.construct == "paragraph named style"),
        "{diagnostics:?}"
    );
    assert_eq!(
        std::fs::read_to_string(&output).expect("markdown"),
        "- a\n\n- b\n\nafter\n"
    );
}
