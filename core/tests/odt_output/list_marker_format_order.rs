use iqleb_core::rich_content::{DocumentBlock, ListItem, Paragraph};

use super::support::{document, run, written, Package};

fn numbered(number: u32, marker: &str) -> DocumentBlock {
    DocumentBlock::Paragraph(Paragraph {
        runs: vec![run("item")],
        list: Some(ListItem {
            level: 0,
            number: Some(number),
            marker: marker.to_owned(),
        }),
        ..Paragraph::default()
    })
}

fn marker_styles(markers: &[(u32, &str)]) -> usize {
    let blocks = markers
        .iter()
        .map(|(number, marker)| numbered(*number, marker))
        .collect();
    let mut package = Package::open(&written(&document(blocks)).bytes);
    package
        .text("content.xml")
        .matches("<text:list-style style:name=\"IqlebList")
        .count()
}

#[test]
fn a_decimal_format_is_tried_before_a_letter_format() {
    assert_eq!(marker_styles(&[(3, "c3"), (4, "c4")]), 1);
}

#[test]
fn a_lowercase_letter_format_is_tried_before_an_uppercase_one() {
    assert_eq!(marker_styles(&[(1, "aA"), (2, "bA")]), 1);
}
