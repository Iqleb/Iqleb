use iqleb_core::OutputFormat;

use super::support::{convert_to, line, plain, span, uri_annotation, zip_part, EXAMPLE};

fn linked_pdf() -> Vec<u8> {
    plain(
        &line(700, "Visit the site now"),
        &[uri_annotation(span(700, 10, 14), EXAMPLE)],
    )
}

#[test]
fn markdown_writes_the_link() {
    let markdown = String::from_utf8(convert_to(&linked_pdf(), OutputFormat::Markdown)).unwrap();

    assert!(
        markdown.contains("Visit the [site](<https://example.com/>) now"),
        "{markdown}"
    );
}

#[test]
fn html_writes_the_link() {
    let html = String::from_utf8(convert_to(&linked_pdf(), OutputFormat::Html)).unwrap();

    assert!(
        html.contains("<a href=\"https://example.com/\" rel=\"noopener noreferrer\">site</a>"),
        "{html}"
    );
}

#[test]
fn epub_writes_the_link() {
    let epub = convert_to(&linked_pdf(), OutputFormat::Epub);

    let content = zip_part(&epub, |name| name.ends_with(".xhtml"));

    assert!(
        content.contains("<a href=\"https://example.com/\" rel=\"noopener noreferrer\">site</a>"),
        "{content}"
    );
}

#[test]
fn docx_writes_the_link() {
    let docx = convert_to(&linked_pdf(), OutputFormat::Docx);

    let document = zip_part(&docx, |name| name == "word/document.xml");
    let relationships = zip_part(&docx, |name| name == "word/_rels/document.xml.rels");

    assert!(document.contains("<w:hyperlink"), "{document}");
    assert!(
        relationships.contains("https://example.com/"),
        "{relationships}"
    );
}
