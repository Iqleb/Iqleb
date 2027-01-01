use super::support::*;
use iqleb_core::rich_content::{Document, DocumentBlock, Link, Paragraph, Run};

const HOSTILE: &str = "# <script>alert(1)</script>\n\n<script>alert(2)</script>\n\n<img src=x onerror=alert(3)>\n\n[js](javascript:alert(4)) [data](data:text/html,x) [web](http://example.com/a?b=1&c=2) [mail](mailto:a@example.com) [file](file:///etc/passwd)\n\n![remote](http://evil.example/x.png)\n";

#[test]
fn hostile_markdown_produces_no_active_content() {
    let (html, diagnostics) = convert_to_html("hostile.md", HOSTILE.as_bytes());
    assert_inert(&html);
    assert_well_formed(&html);
    assert!(!html.contains("onerror"), "{html}");
    assert!(html.contains(
        "<a href=\"http://example.com/a?b=1&amp;c=2\" rel=\"noopener noreferrer\">web</a>"
    ));
    assert!(html.contains("<a href=\"mailto:a@example.com\" rel=\"noopener noreferrer\">mail</a>"));
    for text in ["js", "data", "file"] {
        assert!(html.contains(text));
    }
    assert!(diagnostics
        .iter()
        .all(|d| d.construct != "image" || d.reason.is_some()));
}

fn linked(target: &str) -> Document {
    document_of(vec![DocumentBlock::Paragraph(Paragraph {
        runs: vec![Run {
            text: "label".to_owned(),
            link: Some(Link {
                target: target.to_owned(),
                title: None,
            }),
            ..Run::default()
        }],
        ..Paragraph::default()
    })])
}

#[test]
fn only_http_https_and_mailto_targets_become_links() {
    for safe in [
        "http://a.example",
        "https://a.example/x",
        "HTTPS://A.EXAMPLE",
        "mailto:a@b.example",
    ] {
        assert!(render(&linked(safe)).contains("<a href="), "{safe}");
    }
    for inert in [
        "javascript:alert(1)",
        " javascript:alert(1)",
        "JaVaScRiPt:alert(1)",
        "data:text/html,x",
        "vbscript:x",
        "file:///etc/passwd",
        "//host/path",
        "#fragment",
        "relative/path",
        "https://a.example/a b",
        "https://a.example/\u{7}",
        "https://",
        "",
    ] {
        let html = render(&linked(inert));
        assert!(!html.contains("<a "), "{inert}");
        assert!(html.contains("label"), "{inert}");
    }
}

#[test]
fn inert_links_are_counted() {
    let document = document_of(vec![DocumentBlock::Paragraph(Paragraph {
        runs: ["javascript:a", "data:b", "https://ok.example"]
            .iter()
            .map(|target| Run {
                text: "t".to_owned(),
                link: Some(Link {
                    target: (*target).to_owned(),
                    title: None,
                }),
                ..Run::default()
            })
            .collect(),
        ..Paragraph::default()
    })]);
    let report = iqleb_core::rich_content::write_html(&document, "f").unwrap();
    assert_eq!(count_of(&report.diagnostics, "hyperlink target"), 2);
}

#[test]
fn text_attributes_and_titles_are_escaped() {
    let mut document = linked("https://a.example/?q=\"><b>&x");
    document.metadata.title = Some("<b>\"T\" & 'U'</b>".to_owned());
    let html = render(&document);
    assert!(html.contains("<title>&lt;b&gt;&quot;T&quot; &amp; &#39;U&#39;&lt;/b&gt;</title>"));
    assert!(html.contains("href=\"https://a.example/?q=&quot;&gt;&lt;b&gt;&amp;x\""));
    assert_inert(&html);
}

#[test]
fn control_characters_are_removed_and_counted() {
    let document = document_of(vec![DocumentBlock::Paragraph(text_paragraph(
        "a\u{0}b\u{7f}c\u{85}d\u{fdd0}e\u{fffe}f\tg",
    ))]);
    let report = iqleb_core::rich_content::write_html(&document, "f").unwrap();
    assert!(
        report.html.contains("<p dir=\"ltr\">abcdef\tg</p>"),
        "{}",
        report.html
    );
    assert_eq!(count_of(&report.diagnostics, "control characters"), 5);
}

#[test]
fn line_breaks_become_br_elements() {
    let html = render(&document_of(vec![DocumentBlock::Paragraph(
        text_paragraph("one\r\ntwo\rthree\nfour"),
    )]));
    assert!(html.contains("one<br>two<br>three<br>four"), "{html}");
}

#[test]
fn the_page_restricts_itself_with_a_content_security_policy() {
    let html = render(&Document::default());
    assert!(html.contains("default-src 'none'; img-src data:; style-src 'unsafe-inline'"));
}

#[test]
fn literal_markup_in_the_model_is_escaped() {
    let html = render(&document_of(vec![DocumentBlock::Paragraph(
        text_paragraph("<script>alert(2)</script><img src=x onerror=alert(3)>"),
    )]));
    assert!(
        html.contains("&lt;script&gt;alert(2)&lt;/script&gt;&lt;img src=x onerror=alert(3)&gt;"),
        "{html}"
    );
    assert_inert(&html);
}
