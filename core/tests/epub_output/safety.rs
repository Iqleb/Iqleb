use super::support::*;
use iqleb_core::rich_content::{DocumentBlock, Link, Paragraph, Run};

fn linked(text: &str, target: &str) -> DocumentBlock {
    DocumentBlock::Paragraph(Paragraph {
        runs: vec![Run {
            text: text.to_owned(),
            link: Some(Link {
                target: target.to_owned(),
                title: None,
            }),
            ..Run::default()
        }],
        ..Paragraph::default()
    })
}

#[test]
fn links_are_limited_to_inert_schemes() {
    let mut package = build(&document_of(vec![
        linked("web", "https://example.com/a?b=1&c=2"),
        linked("mail", "mailto:a@example.com"),
        linked("script", "javascript:alert(1)"),
        linked("data", "data:text/html,x"),
        linked("file", "file:///etc/passwd"),
    ]));
    let chapter = package.text("OEBPS/chapter-0001.xhtml");
    assert!(chapter.contains("href=\"https://example.com/a?b=1&amp;c=2\""));
    assert!(chapter.contains("href=\"mailto:a@example.com\""));
    for forbidden in ["javascript:", "data:", "file:"] {
        assert!(!chapter.contains(forbidden), "{forbidden}");
    }
    assert_well_formed_xml("chapter", &chapter);
}

#[test]
fn the_package_has_no_scripts_external_resources_or_event_handlers() {
    let mut package = build(&document_of(vec![
        paragraph("<script>alert(1)</script>"),
        paragraph("<img src=\"http://example.com/x.png\" onerror=\"x()\">"),
    ]));
    for name in package.names.clone() {
        if !name.ends_with(".xhtml") && !name.ends_with(".opf") {
            continue;
        }
        let text = package.text(&name).to_ascii_lowercase();
        for forbidden in [
            "<script",
            "<iframe",
            "<object",
            "<embed",
            "<img src=\"http",
            "<base",
        ] {
            assert!(!text.contains(forbidden), "{name}: {forbidden}");
        }
        assert!(!text.contains("properties=\"scripted\""));
    }
    let chapter = package.text("OEBPS/chapter-0001.xhtml");
    assert!(chapter.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert_well_formed_xml("chapter", &chapter);
}

#[test]
fn characters_xml_cannot_carry_are_removed_and_counted() {
    let mut document = document_of(vec![paragraph("a\u{1}b\u{b}c")]);
    document.metadata.title = Some("T\u{2}itle".to_owned());
    let report = iqleb_core::rich_content::write_epub(&document, "t", &|| false).unwrap();
    let mut package = Package::open(report.bytes);
    let chapter = package.text("OEBPS/chapter-0001.xhtml");
    assert!(chapter.contains(">abc</p>"));
    assert!(package
        .text("OEBPS/content.opf")
        .contains("<dc:title>Title</dc:title>"));
    assert_well_formed_xml("chapter", &chapter);
    assert!(report
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.reason.as_ref().unwrap().id == "epub-write-control-removed"));
}

#[test]
fn metadata_text_is_escaped() {
    let mut document = document_of(vec![paragraph("x")]);
    document.metadata.title = Some("<b>\"T\" & 'U'</b>".to_owned());
    document.metadata.authors = vec!["A & B".to_owned()];
    let mut package = build(&document);
    let opf = package.text("OEBPS/content.opf");
    assert_well_formed_xml("content.opf", &opf);
    assert!(
        opf.contains("&lt;b&gt;&quot;T&quot; &amp; &#39;U&#39;&lt;/b&gt;"),
        "{opf}"
    );
}
