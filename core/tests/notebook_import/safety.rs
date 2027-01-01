use super::support::*;
use iqleb_core::OutputFormat;
use tempfile::TempDir;

#[test]
fn no_target_contains_active_content() {
    for target in TARGETS {
        let text = text_of("active-content.ipynb", target).to_ascii_lowercase();
        for active in [
            "<script",
            "<svg",
            "<iframe",
            "<object",
            "<embed",
            "<img src=x",
            "onerror=",
            "onload=",
            "javascript:",
            "alert('html')",
            "alert('js')",
            "alert('svg')",
            "alert('md')",
            "<b>bold</b>",
            "model_id",
        ] {
            assert!(
                !text.contains(active),
                "{target:?} contains {active}: {text}"
            );
        }
    }
}

#[test]
fn raw_script_text_stays_inert_text() {
    let book = notebook(vec![raw_cell("<script>alert('raw')</script>")]);
    let html = convert_value(&book, OutputFormat::Html);
    assert!(
        html.contains("&lt;script&gt;alert(&#39;raw&#39;)&lt;/script&gt;"),
        "{html}"
    );
    assert!(!html.contains("<script"), "{html}");
    let markdown = convert_value(&book, OutputFormat::Markdown);
    assert!(markdown.contains("\\<script\\>"), "{markdown}");
}

#[test]
fn the_html_target_loads_nothing_but_data_images() {
    let html = text_of("active-content.ipynb", OutputFormat::Html);
    assert!(html.contains("default-src 'none'"), "{html}");
    for source in html.split("src=\"").skip(1) {
        assert!(source.starts_with("data:image/"), "{source}");
    }
    assert!(!html.contains("href="), "{html}");
}

#[test]
fn dropped_active_outputs_are_counted() {
    let dir = TempDir::new().expect("tempdir");
    let path = copy_fixture(dir.path(), "active-content.ipynb");
    let report = iqleb_core::rich_content::read_notebook(&path).expect("read");
    let message = diagnostic_message(&report.document, "active output").expect("diagnostic");
    assert!(
        message.starts_with("4 HTML, SVG, JavaScript or widget"),
        "{message}"
    );
}

#[test]
fn a_link_with_a_script_scheme_loses_its_target() {
    let document = read_value(&notebook(vec![markdown_cell(
        "[go](javascript:alert(1)) [ok](https://example.com)",
    )]));
    let links: Vec<_> = match &blocks(&document)[0] {
        iqleb_core::rich_content::DocumentBlock::Paragraph(paragraph) => paragraph
            .runs
            .iter()
            .filter_map(|run| run.link.as_ref().map(|link| link.target.clone()))
            .collect(),
        other => panic!("{other:?}"),
    };
    assert_eq!(links, ["https://example.com"]);
}
