use std::collections::BTreeSet;

use super::support::*;
use crate::common::reason_locales::assert_reasons;
use iqleb_core::rich_content::{
    read_html_bytes, write_html, Document, DocumentBlock, ListItem, Paragraph,
};

fn list(items: &[(u8, Option<u32>, &str)]) -> Document {
    document_of(
        items
            .iter()
            .map(|(level, number, marker)| {
                DocumentBlock::Paragraph(Paragraph {
                    list: Some(ListItem {
                        level: *level,
                        number: *number,
                        marker: (*marker).to_owned(),
                    }),
                    ..text_paragraph("x")
                })
            })
            .collect(),
    )
}

fn list_tags(html: &str) -> Vec<&str> {
    html.lines()
        .filter_map(|line| line.find("<ol").or(line.find("<ul")).map(|at| &line[at..]))
        .collect()
}

fn markers(html: &str) -> Vec<String> {
    read_html_bytes(html.as_bytes(), &|| false)
        .unwrap()
        .document
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .filter_map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => paragraph.list.as_ref(),
            _ => None,
        })
        .map(|item| item.marker.clone())
        .collect()
}

#[test]
fn letter_and_roman_markers_survive_a_round_trip() {
    let items = [
        (0, Some(1), "a."),
        (0, Some(2), "b."),
        (1, Some(1), "i."),
        (1, Some(2), "ii."),
        (2, Some(27), "AA."),
        (1, Some(4), "iv."),
        (0, Some(9), "i."),
    ];
    let html = render(&list(&items));
    assert_eq!(
        list_tags(&html),
        [
            "<ol type=\"a\">",
            "<ol type=\"i\">",
            "<ol type=\"A\" start=\"27\">",
        ],
        "{html}"
    );
    assert_eq!(markers(&html), items.map(|(_, _, marker)| marker));
    assert_well_formed(&html);
}

#[test]
fn a_change_of_marker_format_starts_a_new_list_that_keeps_counting() {
    let items = [
        (0, Some(1), "1."),
        (0, Some(2), "2."),
        (0, Some(3), "III."),
        (1, None, "•"),
        (0, Some(4), "4."),
    ];
    let html = render(&list(&items));
    assert_eq!(
        list_tags(&html),
        [
            "<ol>",
            "<ol type=\"I\" start=\"3\">",
            "<ul>",
            "<ol start=\"4\">",
        ],
        "{html}"
    );
    assert_well_formed(&html);
}

#[test]
fn markers_html_cannot_hold_are_numbered_and_counted_once_per_item() {
    let held = [
        (0, Some(1), "a)"),
        (0, Some(2), "(b)"),
        (0, Some(3), "3."),
        (0, None, "•"),
        (0, Some(0), "0."),
        (0, Some(4000), "4000."),
    ];
    let report = write_html(&list(&held), "f").unwrap();
    assert!(report.diagnostics.is_empty(), "{:?}", report.diagnostics);

    let changed = [
        (0, Some(1), "2.1."),
        (0, Some(2), "02."),
        (0, Some(3), "Step 3"),
        (0, Some(4), "4."),
    ];
    let report = write_html(&list(&changed), "f").unwrap();
    assert_eq!(list_tags(&report.html), ["<ol>"]);
    assert_eq!(count_of(&report.diagnostics, "list marker"), 3);
    assert_reasons(&report.diagnostics, &mut BTreeSet::new());
}
