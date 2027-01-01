use iqleb_core::rich_content::{DocumentBlock, ListItem, Paragraph};

use super::support::{document, paragraphs, roundtrip, run, written};

fn numbered(level: u8, number: u32, marker: &str) -> DocumentBlock {
    DocumentBlock::Paragraph(Paragraph {
        runs: vec![run("item")],
        list: Some(ListItem {
            level,
            number: Some(number),
            marker: marker.to_owned(),
        }),
        ..Paragraph::default()
    })
}

fn markers(document: &iqleb_core::rich_content::Document) -> Vec<String> {
    paragraphs(document)
        .into_iter()
        .filter_map(|paragraph| paragraph.list.as_ref().map(|item| item.marker.clone()))
        .collect()
}

#[test]
fn lettered_and_roman_markers_round_trip_without_a_warning() {
    let document = document(vec![
        numbered(0, 1, "a)"),
        numbered(0, 2, "b)"),
        numbered(1, 1, "(i)"),
        numbered(1, 2, "(ii)"),
        numbered(0, 3, "C."),
        numbered(0, 4, "IV."),
        numbered(0, 5, "5."),
    ]);
    let report = written(&document);
    assert!(report.diagnostics.is_empty());
    assert_eq!(
        markers(&roundtrip(&document)),
        ["a)", "b)", "(i)", "(ii)", "C.", "IV.", "5."]
    );
}

#[test]
fn only_the_marker_styles_beyond_the_limit_are_reported() {
    let blocks = (0..65_u32)
        .map(|index| {
            let prefix = char::from_u32(0x4e00 + index).expect("a CJK character");
            numbered(0, 1, &format!("{prefix}1)"))
        })
        .collect();
    let report = written(&document(blocks));
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(report.diagnostics[0].construct, "list marker format");
    assert!(report.diagnostics[0].message.starts_with("1 "));
}
