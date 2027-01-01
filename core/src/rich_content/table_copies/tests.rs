use super::super::{InlineImage, Link, ListItem, Paragraph, Run, TableCell};
use super::{cell_bytes, TableCopies, MAX_COPIED_TABLE_BYTES};

fn cell(run: Run) -> TableCell {
    TableCell {
        paragraphs: vec![Paragraph {
            runs: vec![run],
            ..Paragraph::default()
        }],
    }
}

#[test]
fn the_limit_itself_is_accepted_and_one_byte_more_is_refused() {
    let mut copies = TableCopies::default();
    copies
        .charge("test", MAX_COPIED_TABLE_BYTES / 4, 4)
        .unwrap();
    let error = copies.charge("test", 1, 1).unwrap_err();
    assert_eq!(error.code().as_str(), "limit-exceeded");
    copies.charge("test", 0, 1).unwrap();
}

#[test]
fn a_count_past_every_number_is_refused() {
    let error = TableCopies::default()
        .charge("test", u64::MAX, usize::MAX)
        .unwrap_err();
    assert_eq!(error.code().as_str(), "limit-exceeded");
}

#[test]
fn a_cell_counts_its_parts_and_every_text_it_owns() {
    let empty = size_of::<TableCell>() + size_of::<Paragraph>() + size_of::<Run>();
    assert_eq!(cell_bytes(&cell(Run::default())), empty as u64);
    let mut full = cell(Run {
        text: "a".to_owned(),
        link: Some(Link {
            target: "b".repeat(20),
            title: Some("c".repeat(300)),
        }),
        image: Some(InlineImage {
            alt_text: Some("d".repeat(4_000)),
            description: Some("e".repeat(50_000)),
        }),
        ..Run::default()
    });
    let paragraph = &mut full.paragraphs[0];
    paragraph.runs[0].style.name = Some("f".repeat(600_000));
    paragraph.runs[0].style.font_family = Some("g".repeat(7_000_000));
    paragraph.style.name = Some("h".repeat(80_000_000));
    paragraph.list = Some(ListItem {
        level: 0,
        number: None,
        marker: "i".repeat(100_000_000),
    });
    assert_eq!(cell_bytes(&full), (empty + 187_654_321) as u64);
}
