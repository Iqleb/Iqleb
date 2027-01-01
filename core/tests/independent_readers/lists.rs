use iqleb_core::rich_content::Document;
use serde_json::Value;

use super::fixtures::{list_starting_at_three, lists};
use super::support::*;

#[derive(Debug, PartialEq)]
pub(super) struct Entry {
    depth: usize,
    kind: String,
    text: String,
}

fn alphabetic(number: u32) -> String {
    char::from_u32(u32::from(b'a') + number - 1)
        .map(String::from)
        .unwrap_or_default()
}

fn kind_of(number: Option<u32>, marker: &str) -> String {
    let Some(number) = number else {
        return "bullet".to_owned();
    };
    let core: String = marker.chars().filter(|c| c.is_alphanumeric()).collect();
    let style = if core.chars().all(|c| c.is_ascii_digit()) {
        "Decimal"
    } else if core.to_lowercase() == alphabetic(number) {
        if core.chars().all(char::is_lowercase) {
            "LowerAlpha"
        } else {
            "UpperAlpha"
        }
    } else if core.chars().all(char::is_lowercase) {
        "LowerRoman"
    } else {
        "UpperRoman"
    };
    let delimiter = match (marker.starts_with('('), marker.ends_with(')')) {
        (true, true) => "TwoParens",
        (false, true) => "OneParen",
        _ => "Period",
    };
    format!("{style} {delimiter}")
}

pub(super) fn iqleb_entries(document: &Document) -> Vec<Entry> {
    paragraphs_in_order(document)
        .into_iter()
        .filter_map(|paragraph| {
            let item = paragraph.list.as_ref()?;
            Some(Entry {
                depth: usize::from(item.level),
                kind: kind_of(item.number, &item.marker),
                text: paragraph_text(paragraph),
            })
        })
        .collect()
}

pub(super) fn pandoc_entries(blocks: &Value, depth: usize, found: &mut Vec<Entry>) {
    for block in blocks.as_array().expect("blocks") {
        let (kind, items) = match block["t"].as_str() {
            Some("BulletList") => ("bullet".to_owned(), &block["c"]),
            Some("OrderedList") => {
                let attributes = &block["c"][0];
                let name = |index: usize| attributes[index]["t"].as_str().unwrap_or_default();
                (format!("{} {}", name(1), name(2)), &block["c"][1])
            }
            _ => continue,
        };
        for item in items.as_array().expect("items") {
            let content = item.as_array().expect("item blocks");
            let text = content
                .iter()
                .find(|inner| matches!(inner["t"].as_str(), Some("Para" | "Plain")))
                .map(|inner| inline_text(&inner["c"]))
                .expect("item text");
            found.push(Entry {
                depth,
                kind: kind.clone(),
                text,
            });
            pandoc_entries(item, depth + 1, found);
        }
    }
}

#[test]
#[ignore]
fn pandoc_reads_list_nesting_and_numbering_styles() {
    let odt = write_to_disk(&lists());
    let expected = iqleb_entries(&iqleb_reading(&odt));
    let mut actual = Vec::new();
    pandoc_entries(&pandoc_json(&odt)["blocks"], 0, &mut actual);
    assert_eq!(actual, expected);
}

#[test]
#[ignore]
fn pandoc_reads_every_list_item_text_in_order() {
    let odt = write_to_disk(&lists());
    let expected = iqleb_texts(&iqleb_reading(&odt));
    assert_same(&pandoc_texts(&pandoc_json(&odt)), &expected);
}

#[test]
#[ignore]
fn soffice_reads_every_list_item_with_its_marker() {
    let odt = write_to_disk(&lists());
    let reading = iqleb_reading(&odt);
    let lines = soffice_text(&odt);
    assert_lines_end_with(&lines, &iqleb_texts(&reading));
    for (line, paragraph) in lines.iter().zip(paragraphs_in_order(&reading)) {
        if let Some(item) = paragraph.list.as_ref().filter(|item| item.number.is_some()) {
            assert!(
                line.starts_with(&item.marker),
                "{line:?} lacks {:?}",
                item.marker
            );
        }
    }
}

#[test]
#[ignore]
fn soffice_exposes_the_list_styles_and_start_value() {
    let odt = write_to_disk(&lists());
    let html = soffice_convert(&odt, "html");
    for expected in [
        "<ul>",
        "<ol type=\"a\">",
        "<ol type=\"A\">",
        "<ol type=\"i\">",
        "<ol type=\"I\">",
    ] {
        assert!(html.contains(expected), "{expected} missing in {html}");
    }
    let started = write_to_disk(&list_starting_at_three());
    let html = soffice_convert(&started, "html");
    assert!(html.contains("<li value=\"3\">"), "{html}");
}

#[test]
#[ignore]
fn pandoc_reads_a_list_that_starts_at_three_as_a_decimal_list() {
    let odt = write_to_disk(&list_starting_at_three());
    let mut actual = Vec::new();
    pandoc_entries(&pandoc_json(&odt)["blocks"], 0, &mut actual);
    let expected = vec![
        Entry {
            depth: 0,
            kind: "Decimal Period".to_owned(),
            text: "third".to_owned(),
        },
        Entry {
            depth: 0,
            kind: "Decimal Period".to_owned(),
            text: "fourth".to_owned(),
        },
    ];
    assert_eq!(actual, expected);
}
