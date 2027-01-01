use crate::common::packages::zip_part;
use std::path::Path;

use iqleb_core::{NoteKind, OutputFormat, SheetSelector};

use super::support::{to_format, two_table_pdf};

fn content(package: &Path) -> String {
    zip_part(package, "content.xml")
}

fn tables(content: &str) -> Vec<(String, Vec<String>)> {
    content
        .split("<table:table table:name=\"")
        .skip(1)
        .map(|chunk| {
            let (name, rest) = chunk.split_once('"').unwrap();
            let cells = rest
                .split("<text:p>")
                .skip(1)
                .map(|cell| cell.split_once("</text:p>").unwrap().0.to_owned())
                .collect();
            (name.to_owned(), cells)
        })
        .collect()
}

#[test]
fn without_a_selector_every_table_becomes_a_sheet_of_one_workbook() {
    let directory = tempfile::tempdir().unwrap();
    let input = two_table_pdf(&directory);
    let (report, output) = to_format(&input, OutputFormat::Ods, None);
    let report = report.expect("ods converts");
    assert_eq!(
        tables(&content(&output)),
        [
            (
                "p1-t1".to_owned(),
                ["A", "B", "C", "D", "E", "F"].map(String::from).to_vec()
            ),
            (
                "p2-t1".to_owned(),
                ["G", "H", "I", "J", "K", "L"].map(String::from).to_vec()
            ),
        ]
    );
    assert_eq!(report.rows, 6);
    assert_eq!(report.note_details[0].kind, NoteKind::PdfTablesDetected);
    assert_eq!(report.note_details[0].columns, ["p1-t1", "p2-t1"]);
}

#[test]
fn a_selector_keeps_one_table_per_file() {
    let directory = tempfile::tempdir().unwrap();
    let input = two_table_pdf(&directory);
    let (report, output) = to_format(&input, OutputFormat::Ods, Some(SheetSelector::Index(1)));
    report.expect("ods converts");
    let found = tables(&content(&output));
    assert_eq!(found.len(), 1);
    assert!(found[0].1.contains(&"G".to_owned()));
}
