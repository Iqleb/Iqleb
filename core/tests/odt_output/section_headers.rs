use iqleb_core::rich_content::{
    Document, DocumentBlock, DocumentSection, HeaderFooter, HeaderFooterId, SimpleTable, TableCell,
    TableRow, MAX_ODT_MASTER_PAGES,
};

use super::support::{block, document, paragraph, roundtrip, text, written, Package};

fn id(name: &str) -> Option<HeaderFooterId> {
    Some(HeaderFooterId(name.to_owned()))
}

fn with_headers(names: &[&str]) -> Document {
    let mut document = document(Vec::new());
    document.sections = names
        .iter()
        .map(|name| {
            let mut section = DocumentSection {
                blocks: vec![block(&format!("body {name}"))],
                ..DocumentSection::default()
            };
            if !name.is_empty() {
                section.headers.default = id(name);
                document.header_footers.insert(
                    HeaderFooterId((*name).to_owned()),
                    HeaderFooter {
                        paragraphs: vec![paragraph(&format!("Header {name}"))],
                    },
                );
            }
            section
        })
        .collect();
    document
}

fn parts(document: &Document) -> (String, String) {
    let mut package = Package::open(&written(document).bytes);
    (package.text("content.xml"), package.text("styles.xml"))
}

fn header_of(document: &Document, section: usize) -> Option<String> {
    let id = document.sections[section].headers.default.as_ref()?;
    Some(text(&document.header_footers[id].paragraphs[0]))
}

#[test]
fn each_distinct_header_set_gets_its_own_master_page() {
    let (content, styles) = parts(&with_headers(&["a", "b"]));
    assert_eq!(styles.matches("<style:master-page ").count(), 2);
    assert!(styles.contains("style:name=\"Section2\""));
    assert!(styles.contains("<style:header><text:p text:style-name=\"Standard\">Header b"));
    assert_eq!(
        content
            .matches("style:master-page-name=\"Section2\"")
            .count(),
        1
    );
}

#[test]
fn a_section_that_repeats_an_earlier_set_reuses_its_master_page() {
    let (content, styles) = parts(&with_headers(&["a", "b", "a"]));
    assert_eq!(styles.matches("<style:master-page ").count(), 2);
    assert_eq!(
        content
            .matches("style:master-page-name=\"Standard\"")
            .count(),
        1
    );
    assert_eq!(
        content
            .matches("style:master-page-name=\"Section2\"")
            .count(),
        1
    );
}

#[test]
fn adjacent_sections_with_the_same_set_make_no_section_break() {
    let (content, styles) = parts(&with_headers(&["a", "a"]));
    assert_eq!(styles.matches("<style:master-page ").count(), 1);
    assert!(!content.contains("master-page-name"));
}

#[test]
fn a_first_section_without_headers_keeps_an_empty_standard_page() {
    let (_, styles) = parts(&with_headers(&["", "b"]));
    let standard = styles
        .split("<style:master-page ")
        .nth(1)
        .expect("standard");
    assert!(!standard.contains("<style:header"));
    assert!(styles.contains("Header b"));
}

#[test]
fn a_section_that_starts_with_a_table_is_opened_by_an_empty_paragraph() {
    let mut document = with_headers(&["a", "b"]);
    document.sections[1].blocks = vec![DocumentBlock::Table(SimpleTable {
        rows: vec![TableRow {
            cells: vec![TableCell {
                paragraphs: vec![paragraph("cell")],
            }],
        }],
        ..SimpleTable::default()
    })];
    let (content, _) = parts(&document);
    assert!(content.contains("style:master-page-name=\"Section2\""));
    let reopened = roundtrip(&document);
    assert_eq!(reopened.sections.len(), 2);
    assert_eq!(header_of(&reopened, 1).as_deref(), Some("Header b"));
}

#[test]
fn later_sections_keep_their_headers_and_footers_in_a_round_trip() {
    let mut document = with_headers(&["a", "b", "a"]);
    document.header_footers.insert(
        HeaderFooterId("f".to_owned()),
        HeaderFooter {
            paragraphs: vec![paragraph("Footer")],
        },
    );
    document.sections[1].footers.default = id("f");
    let reopened = roundtrip(&document);
    assert_eq!(reopened.sections.len(), 3);
    let headers: Vec<_> = (0..3).map(|index| header_of(&reopened, index)).collect();
    assert_eq!(
        headers,
        [
            Some("Header a".to_owned()),
            Some("Header b".to_owned()),
            Some("Header a".to_owned())
        ]
    );
    assert_eq!(reopened.sections[0].headers, reopened.sections[2].headers);
    assert!(reopened.sections[0].footers.default.is_none());
    let footer = reopened.sections[1]
        .footers
        .default
        .as_ref()
        .expect("footer");
    assert_eq!(
        text(&reopened.header_footers[footer].paragraphs[0]),
        "Footer"
    );
    let bodies: Vec<_> = reopened
        .sections
        .iter()
        .map(|section| match &section.blocks[0] {
            DocumentBlock::Paragraph(paragraph) => text(paragraph),
            _ => String::new(),
        })
        .collect();
    assert_eq!(bodies, ["body a", "body b", "body a"]);
    assert!(written(&document).diagnostics.is_empty());
}

fn distinct(count: usize) -> Document {
    let names: Vec<String> = (0..count).map(|index| format!("h{index}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    with_headers(&names)
}

#[test]
fn the_master_page_limit_is_written_without_a_report() {
    let document = distinct(MAX_ODT_MASTER_PAGES);
    let report = written(&document);
    assert!(report.diagnostics.is_empty());
    assert_eq!(roundtrip(&document).sections.len(), MAX_ODT_MASTER_PAGES);
}

#[test]
fn sets_beyond_the_master_page_limit_are_reported_and_share_the_last_page() {
    let document = distinct(MAX_ODT_MASTER_PAGES + 5);
    let (_, styles) = parts(&document);
    assert_eq!(
        styles.matches("<style:master-page ").count(),
        MAX_ODT_MASTER_PAGES
    );
    let report = written(&document);
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(report.diagnostics[0].construct, "section header or footer");
    assert!(report.diagnostics[0].message.starts_with("5 "));
    let reopened = roundtrip(&document);
    assert_eq!(reopened.sections.len(), MAX_ODT_MASTER_PAGES);
    assert_eq!(reopened.sections[MAX_ODT_MASTER_PAGES - 1].blocks.len(), 6);
}

#[test]
fn thousands_of_sections_over_few_sets_stay_within_the_limit() {
    let names: Vec<&str> = (0..5_000).map(|index| ["a", "b", "c"][index % 3]).collect();
    let document = with_headers(&names);
    let (_, styles) = parts(&document);
    assert_eq!(styles.matches("<style:master-page ").count(), 3);
    assert_eq!(roundtrip(&document).sections.len(), 5_000);
}

#[test]
fn a_document_without_sections_still_writes_a_standard_master_page() {
    let mut empty = document(Vec::new());
    empty.sections.clear();
    let (_, styles) = parts(&empty);
    assert!(styles.contains("<style:master-page style:name=\"Standard\""));
}
