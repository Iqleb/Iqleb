use crate::common::options::options_for;
use crate::common::write_file;
use iqleb_core::{convert, OutputFormat};
use std::fmt::Write as _;
use std::path::Path;

const SAMPLE: usize = 10_050;

fn header(columns: &str) -> String {
    let mut text = format!("{columns}\n");
    let width = columns.split(',').count();
    for row in 0..SAMPLE {
        let cells: Vec<String> = (0..width).map(|_| row.to_string()).collect();
        writeln!(text, "{}", cells.join(",")).unwrap();
    }
    text
}

fn note_of(input: &Path) -> String {
    let options = options_for(OutputFormat::Jsonl);
    let report = convert(input, &input.with_extension("jsonl"), &options, |_| {}).unwrap();
    assert_eq!(report.notes.len(), 1, "{:?}", report.notes);
    report.notes[0].clone()
}

#[test]
fn one_record_with_markers_in_every_column_names_every_marker() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "mk2.csv", header("a,b,c") + "NA,NA,NA\n");
    let note = note_of(&input);
    assert!(
        note.contains("Missing-value markers among the rejected values: 'NA' in column 'a', 'NA' in column 'b', 'NA' in column 'c'. Iqleb keeps"),
        "{note}"
    );
}

#[test]
fn markers_in_one_record_match_markers_spread_over_records() {
    let dir = tempfile::tempdir().unwrap();
    let spread = write_file(
        dir.path(),
        "mk1.csv",
        header("a,b,c") + "NA,5,6\n7,N/A,8\n9,10,null\n",
    );
    let together = write_file(dir.path(), "mk3.csv", header("a,b,c") + "NA,N/A,null\n");
    assert_eq!(note_of(&spread), note_of(&together));
}

#[test]
fn only_the_marker_values_of_a_record_are_named() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "mixed.csv", header("a,b,c,d") + "NA,x,null,5\n");
    let note = note_of(&input);
    assert!(
        note.contains("rejected values: 'NA' in column 'a', 'null' in column 'c'. Iqleb keeps"),
        "{note}"
    );
}

#[test]
fn columns_are_listed_in_file_order() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::from("a,b,c\n");
    for row in 0..SAMPLE {
        writeln!(text, "{row},{row},1.5").unwrap();
    }
    text.push_str("abc,def,ghi\n");
    let input = write_file(dir.path(), "tr2.csv", text);
    assert!(
        note_of(&input).starts_with("Read columns 'a', 'b', 'c' as text"),
        "{}",
        note_of(&input)
    );
}

#[test]
fn markers_of_one_record_are_listed_in_file_order_across_types() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::from("a,b,c\n");
    for row in 0..SAMPLE {
        writeln!(text, "2020-01-{:02},{row},{row}.5", row % 28 + 1).unwrap();
    }
    text.push_str("NA,NA,NA\n");
    let input = write_file(dir.path(), "types.csv", text);
    let note = note_of(&input);
    assert!(
        note.starts_with("Read columns 'a', 'b', 'c' as text"),
        "{note}"
    );
    assert!(
        note.contains("'NA' in column 'a', 'NA' in column 'b', 'NA' in column 'c'. Iqleb keeps"),
        "{note}"
    );
}

#[test]
fn inspect_names_every_marker_column_in_file_order() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "mk2.csv", header("a,b,c") + "NA,NA,NA\n");
    let inspection = iqleb_core::inspect_with(&input, None, &Default::default()).unwrap();
    let note = inspection.notes.join("\n");
    assert!(
        note.starts_with("Read columns 'a', 'b', 'c' as text"),
        "{note}"
    );
    assert!(
        note.contains("'NA' in column 'a', 'NA' in column 'b', 'NA' in column 'c'. Iqleb keeps"),
        "{note}"
    );
}
