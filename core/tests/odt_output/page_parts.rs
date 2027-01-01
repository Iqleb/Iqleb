use iqleb_core::rich_content::{Document, DocumentSection, HeaderFooter, HeaderFooterId};

use super::support::{block, document, paragraph, roundtrip, text, written};

fn with_parts(parts: &[(&str, &str)]) -> Document {
    let mut document = document(vec![block("body")]);
    for (id, line) in parts {
        document.header_footers.insert(
            HeaderFooterId((*id).to_owned()),
            HeaderFooter {
                paragraphs: vec![paragraph(line)],
            },
        );
    }
    document
}

fn id(name: &str) -> Option<HeaderFooterId> {
    Some(HeaderFooterId(name.to_owned()))
}

fn line(document: &Document, id: &Option<HeaderFooterId>) -> String {
    text(&document.header_footers[id.as_ref().expect("a part")].paragraphs[0])
}

#[test]
fn a_header_that_only_the_first_page_uses_is_written() {
    let mut document = with_parts(&[("first", "First header")]);
    document.sections[0].headers.first_page = id("first");
    let reopened = roundtrip(&document);
    let headers = &reopened.sections[0].headers;
    assert_eq!(line(&reopened, &headers.first_page), "First header");
    assert!(headers.default.is_none() && headers.even_page.is_none());
}

#[test]
fn a_footer_that_only_even_pages_use_is_written() {
    let mut document = with_parts(&[("even", "Even footer")]);
    document.sections[0].footers.even_page = id("even");
    let reopened = roundtrip(&document);
    let footers = &reopened.sections[0].footers;
    assert_eq!(line(&reopened, &footers.even_page), "Even footer");
    assert!(footers.default.is_none() && footers.first_page.is_none());
}

fn two_sections(first: &str, second: &str) -> Document {
    let mut document = with_parts(&[("a", "Header A"), ("b", "Header B")]);
    let section = |header: &str| {
        let mut section = DocumentSection {
            blocks: vec![block("body")],
            ..DocumentSection::default()
        };
        section.headers.default = id(header);
        section
    };
    document.sections = vec![section(first), section(second)];
    document
}

#[test]
fn sections_with_the_same_headers_and_footers_are_not_reported() {
    assert!(written(&two_sections("a", "a")).diagnostics.is_empty());
}

#[test]
fn several_authors_are_written_as_one_joined_name() {
    let mut document = document(vec![block("body")]);
    for (authors, expected) in [
        (vec!["Ada", "Grace"], vec!["Ada; Grace"]),
        (vec!["Ada"], vec!["Ada"]),
        (vec![], vec![]),
    ] {
        document.metadata.authors = authors.into_iter().map(ToOwned::to_owned).collect();
        assert_eq!(roundtrip(&document).metadata.authors, expected);
    }
}
