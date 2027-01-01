use std::fmt::Write as _;

use crate::common::write_file;

use super::support::{extract, fixture, to_pdf};

#[test]
fn a_tall_table_repeats_its_header_at_the_top_of_every_page() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::from("id,label\n");
    for row in 0..150 {
        let _ = writeln!(text, "{row},row {row}");
    }
    let input = write_file(dir.path(), "tall.csv", text);
    let (pdf, report) = to_pdf(&input, dir.path());
    let pages = extract(&pdf).pages;
    assert!(pages.len() >= 3);
    assert_eq!(report.document.unwrap().pages, Some(pages.len()));
    for page in &pages {
        assert_eq!(&page[..2], ["id", "label"]);
    }
    let rows: Vec<&String> = pages
        .iter()
        .flat_map(|page| page.iter().skip(2).step_by(2))
        .collect();
    let expected: Vec<String> = (0..150).map(|row| row.to_string()).collect();
    assert_eq!(rows, expected.iter().collect::<Vec<_>>());
}

#[test]
fn a_wide_table_turns_landscape_and_prints_column_bands_down_then_over() {
    let dir = tempfile::tempdir().unwrap();
    let mut text: String = (0..14).map(|column| format!("column {column},")).collect();
    text.pop();
    text.push('\n');
    for row in 0..120 {
        let cells: Vec<String> = (0..14)
            .map(|column| format!("value {row}-{column} in a wide column"))
            .collect();
        let _ = writeln!(text, "{}", cells.join(","));
    }
    let input = write_file(dir.path(), "wide.csv", text);
    let (pdf, _) = to_pdf(&input, dir.path());
    let extracted = extract(&pdf);
    assert!(extracted
        .media
        .iter()
        .all(|media| media == "0 0 841.8898 595.2756"));
    let firsts: Vec<&str> = extracted
        .pages
        .iter()
        .map(|page| page[0].as_str())
        .collect();
    let bands: Vec<&[&str]> = firsts.chunk_by(|a, b| a == b).collect();
    assert!(bands.len() >= 2);
    assert_eq!(bands[0][0], "column 0");
    assert!(bands
        .iter()
        .all(|band| band.len() == bands[0].len() && band.len() >= 2));
    let starts: Vec<usize> = bands
        .iter()
        .map(|band| band[0]["column ".len()..].parse().unwrap())
        .collect();
    assert!(starts.windows(2).all(|pair| pair[0] < pair[1]));
}

#[test]
fn a_narrow_table_stays_portrait() {
    let dir = tempfile::tempdir().unwrap();
    let (pdf, _) = to_pdf(&fixture("ligatures.csv"), dir.path());
    assert_eq!(extract(&pdf).media, ["0 0 595.2756 841.8898"]);
}
