use iqleb_core::rich_content::{Document, DocumentBlock, MAX_ODT_MASTER_PAGES};

use super::support::*;

fn master(name: &str, header: &str) -> String {
    format!("<style:master-page style:name=\"{name}\"><style:header><text:p>{header}</text:p></style:header></style:master-page>")
}

fn style(name: &str, family: &str, master: &str) -> String {
    format!("<style:style style:name=\"{name}\" style:family=\"{family}\" style:master-page-name=\"{master}\"/>")
}

fn read_masters(masters: &str, automatic: &str, body: &str) -> Document {
    let mut package = Package::body(automatic, body);
    package.styles = Some(styles("", masters));
    package.read().expect("read odt")
}

fn header(document: &Document, section: usize) -> Option<String> {
    let id = document.sections[section].headers.default.as_ref()?;
    Some(text(&document.header_footers[id].paragraphs[0]))
}

fn section_texts(document: &Document) -> Vec<Vec<String>> {
    document
        .sections
        .iter()
        .map(|section| {
            section
                .blocks
                .iter()
                .map(|block| match block {
                    DocumentBlock::Paragraph(paragraph) => text(paragraph),
                    DocumentBlock::PageBreak => "<break>".to_owned(),
                    DocumentBlock::Table(_) => "<table>".to_owned(),
                    _ => "<other>".to_owned(),
                })
                .collect()
        })
        .collect()
}

fn two_pages() -> String {
    master("Standard", "H1") + &master("Second", "H2")
}

#[test]
fn a_paragraph_style_with_a_master_page_starts_a_section() {
    let document = read_masters(
        &two_pages(),
        &style("P1", "paragraph", "Second"),
        "<text:p>one</text:p><text:p text:style-name=\"P1\">two</text:p><text:p>three</text:p>",
    );
    assert_eq!(
        section_texts(&document),
        [vec!["one"], vec!["two", "three"]]
    );
    assert_eq!(header(&document, 0).as_deref(), Some("H1"));
    assert_eq!(header(&document, 1).as_deref(), Some("H2"));
}

#[test]
fn a_table_style_with_a_master_page_starts_a_section() {
    let document = read_masters(
        &two_pages(),
        &style("T1", "table", "Second"),
        "<text:p>one</text:p><table:table table:style-name=\"T1\"><table:table-row><table:table-cell><text:p>cell</text:p></table:table-cell></table:table-row></table:table>",
    );
    assert_eq!(section_texts(&document), [vec!["one"], vec!["<table>"]]);
    assert_eq!(header(&document, 1).as_deref(), Some("H2"));
}

#[test]
fn a_parent_style_master_page_is_inherited() {
    let automatic = format!(
        "{}<style:style style:name=\"P2\" style:family=\"paragraph\" style:parent-style-name=\"P1\"/>",
        style("P1", "paragraph", "Second")
    );
    let document = read_masters(
        &two_pages(),
        &automatic,
        "<text:p>one</text:p><text:p text:style-name=\"P2\">two</text:p>",
    );
    assert_eq!(header(&document, 1).as_deref(), Some("H2"));
}

#[test]
fn the_same_master_page_again_is_a_page_break() {
    let document = read_masters(
        &two_pages(),
        &style("P1", "paragraph", "Standard"),
        "<text:p text:style-name=\"P1\">one</text:p><text:p text:style-name=\"P1\">two</text:p>",
    );
    assert_eq!(section_texts(&document), [vec!["one", "<break>", "two"]]);
}

#[test]
fn a_first_paragraph_that_names_a_master_page_selects_it_for_the_first_section() {
    let document = read_masters(
        &two_pages(),
        &style("P1", "paragraph", "Second"),
        "<text:p text:style-name=\"P1\">one</text:p><text:p>two</text:p>",
    );
    assert_eq!(section_texts(&document), [vec!["one", "two"]]);
    assert_eq!(header(&document, 0).as_deref(), Some("H2"));
}

#[test]
fn an_unknown_master_page_name_changes_nothing() {
    let document = read_masters(
        &two_pages(),
        &style("P1", "paragraph", "Missing"),
        "<text:p>one</text:p><text:p text:style-name=\"P1\">two</text:p>",
    );
    assert_eq!(section_texts(&document), [vec!["one", "two"]]);
}

#[test]
fn a_master_page_name_inside_a_table_cell_changes_nothing() {
    let document = read_masters(
        &two_pages(),
        &style("P1", "paragraph", "Second"),
        "<table:table><table:table-row><table:table-cell><text:p text:style-name=\"P1\">cell</text:p></table:table-cell></table:table-row></table:table>",
    );
    assert_eq!(document.sections.len(), 1);
}

#[test]
fn a_master_page_that_nothing_uses_adds_no_section() {
    let document = read_masters(&two_pages(), "", "<text:p>one</text:p>");
    assert_eq!(document.sections.len(), 1);
    assert_eq!(header(&document, 0).as_deref(), Some("H1"));
}

#[test]
fn a_libreoffice_two_section_document_reads_as_two_sections() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/odt/libreoffice-two-sections.odt");
    let document = iqleb_core::rich_content::read_odt(&path)
        .expect("the fixture reads")
        .document;
    assert_eq!(
        section_texts(&document),
        [vec!["one", "two"], vec!["three"]]
    );
    assert_eq!(header(&document, 0).as_deref(), Some("HA"));
    assert_eq!(header(&document, 1).as_deref(), Some("HB"));
}

#[test]
fn master_pages_beyond_the_limit_are_not_read_and_are_reported() {
    let count = MAX_ODT_MASTER_PAGES + 3;
    let masters: String = (0..count)
        .map(|index| master(&format!("M{index}"), &format!("H{index}")))
        .collect();
    let automatic: String = (0..count)
        .map(|index| style(&format!("P{index}"), "paragraph", &format!("M{index}")))
        .collect();
    let body: String = (0..count)
        .map(|index| format!("<text:p text:style-name=\"P{index}\">p{index}</text:p>"))
        .collect();
    let document = read_masters(&masters, &automatic, &body);
    assert_eq!(document.sections.len(), MAX_ODT_MASTER_PAGES);
    let last = MAX_ODT_MASTER_PAGES - 1;
    assert_eq!(header(&document, last), Some(format!("H{last}")));
    assert_eq!(document.sections[last].blocks.len(), 4);
    assert_eq!(
        diagnostic_constructs(&document),
        ["section header or footer"]
    );
    assert!(document.diagnostics[0].message.starts_with("3 "));
}

#[test]
fn thousands_of_alternating_sections_read_in_linear_time() {
    let body: String = (0..5_000)
        .map(|index| {
            let style = if index % 2 == 0 { "P1" } else { "P2" };
            format!("<text:p text:style-name=\"{style}\">p</text:p>")
        })
        .collect();
    let automatic = style("P1", "paragraph", "Second") + &style("P2", "paragraph", "Standard");
    let document = read_masters(&two_pages(), &automatic, &body);
    assert_eq!(document.sections.len(), 5_000);
}

#[test]
fn three_master_pages_keep_their_own_headers() {
    let masters = two_pages() + &master("Third", "H3");
    let automatic = style("P1", "paragraph", "Second") + &style("P2", "paragraph", "Third");
    let document = read_masters(
        &masters,
        &automatic,
        "<text:p>one</text:p><text:p text:style-name=\"P1\">two</text:p><text:p text:style-name=\"P2\">three</text:p>",
    );
    assert_eq!(header(&document, 0).as_deref(), Some("H1"));
    assert_eq!(header(&document, 1).as_deref(), Some("H2"));
    assert_eq!(header(&document, 2).as_deref(), Some("H3"));
}

#[test]
fn an_unknown_master_page_name_keeps_the_page_break_of_the_style() {
    let automatic = "<style:style style:name=\"P1\" style:family=\"paragraph\" style:master-page-name=\"Missing\"><style:paragraph-properties fo:break-before=\"page\"/></style:style>";
    let document = read_masters(
        &two_pages(),
        automatic,
        "<text:p>one</text:p><text:p text:style-name=\"P1\">two</text:p>",
    );
    assert_eq!(section_texts(&document), [vec!["one", "<break>", "two"]]);
}

#[test]
fn a_master_page_change_with_a_page_break_adds_no_extra_break() {
    let automatic = "<style:style style:name=\"P1\" style:family=\"paragraph\" style:master-page-name=\"Second\"><style:paragraph-properties fo:break-before=\"page\"/></style:style>";
    let document = read_masters(
        &two_pages(),
        automatic,
        "<text:p>one</text:p><text:p text:style-name=\"P1\">two</text:p>",
    );
    assert_eq!(section_texts(&document), [vec!["one"], vec!["two"]]);
}

#[test]
fn a_master_page_change_with_no_block_after_it_still_selects_its_header() {
    let document = read_masters(
        &two_pages(),
        &style("T1", "table", "Second"),
        "<text:p>one</text:p><table:table table:style-name=\"T1\"/>",
    );
    assert_eq!(document.sections.len(), 2);
    assert_eq!(header(&document, 1).as_deref(), Some("H2"));
}
