use iqleb_core::rich_content::{
    DocumentBlock, ListItem, Paragraph, SimpleTable, TableCell, TableRow,
};

use super::support::{document, paragraph, run, written, Package};

fn item(level: u8, number: Option<u32>, marker: &str) -> DocumentBlock {
    DocumentBlock::Paragraph(Paragraph {
        runs: vec![run("item")],
        list: Some(ListItem {
            level,
            number,
            marker: marker.to_owned(),
        }),
        ..Paragraph::default()
    })
}

fn content(blocks: Vec<DocumentBlock>) -> String {
    Package::open(&written(&document(blocks)).bytes).text("content.xml")
}

#[test]
fn a_plain_decimal_marker_uses_the_shared_numbers_style() {
    let content = content(vec![item(0, Some(1), "1.")]);
    assert!(content.contains("<text:list text:style-name=\"IqlebNumbers\">"));
    assert!(!content.contains("<text:list-style style:name=\"IqlebList"));
}

#[test]
fn a_skipped_level_inherits_the_style_of_the_list_above_it() {
    let content = content(vec![
        item(0, Some(1), "1."),
        item(2, Some(1), "1."),
        item(1, Some(2), "2."),
    ]);
    assert_eq!(content.matches("<text:list ").count(), 3);
    assert_eq!(
        content
            .matches("<text:list text:style-name=\"IqlebNumbers\">")
            .count(),
        3
    );
}

#[test]
fn a_list_that_starts_below_the_first_level_opens_bullet_lists_above_it() {
    let content = content(vec![item(1, Some(1), "1.")]);
    assert!(content.contains(
        "<text:list text:style-name=\"IqlebBullets\"><text:list-item><text:list text:style-name=\"IqlebNumbers\">"
    ));
}

fn table_at(level: u8) -> DocumentBlock {
    DocumentBlock::Table(SimpleTable {
        rows: vec![TableRow {
            cells: vec![TableCell {
                paragraphs: vec![paragraph("cell")],
            }],
        }],
        list_level: Some(level),
        ..SimpleTable::default()
    })
}

fn marker_styles(markers: &[(u32, &str)]) -> usize {
    let blocks = markers
        .iter()
        .map(|(number, marker)| item(0, Some(*number), marker))
        .collect();
    content(blocks)
        .matches("<text:list-style style:name=\"IqlebList")
        .count()
}

#[test]
fn a_marker_affix_of_eight_characters_still_gets_a_list_style() {
    assert_eq!(marker_styles(&[(3, "--------3")]), 1);
    assert_eq!(marker_styles(&[(3, "---------3")]), 0);
}

#[test]
fn a_table_opening_a_list_level_does_not_make_it_numbered() {
    let content = content(vec![table_at(0), item(0, None, "\u{2022}")]);
    assert_eq!(content.matches("<text:list ").count(), 1);
}

#[test]
fn a_list_opened_below_the_first_level_is_not_numbered() {
    let content = content(vec![item(1, Some(1), "1."), item(0, None, "\u{2022}")]);
    assert_eq!(content.matches("<text:list ").count(), 2);
}

#[test]
fn a_table_below_the_current_list_level_opens_a_nested_list() {
    let reopened =
        super::support::roundtrip(&document(vec![item(0, None, "\u{2022}"), table_at(1)]));
    let DocumentBlock::Table(table) = &super::support::blocks(&reopened)[1] else {
        panic!("a table block")
    };
    assert_eq!(table.list_level, Some(1));
}
