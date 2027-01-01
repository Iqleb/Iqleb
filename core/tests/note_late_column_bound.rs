use crate::common::options::options_for;
use crate::common::write_file;
use iqleb_core::{convert, inspect, NoteDetail, NoteKind, OutputFormat};
use rust_xlsxwriter::Workbook;
use std::fmt::Write as _;
use std::path::Path;

const LISTED: usize = 12;
const SAMPLE_ROWS: usize = 10_001;

fn names(width: usize) -> Vec<String> {
    (0..width).map(|i| format!("c{i}")).collect()
}

fn long_names(width: usize) -> Vec<String> {
    (0..width)
        .map(|i| format!("{i:03}{}", "n".repeat(100)))
        .collect()
}

fn listed(columns: &[String], before: &str) -> String {
    columns
        .iter()
        .take(LISTED)
        .map(|column| format!("{before}'{column}'"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn remainder(more: usize) -> String {
    if more > 0 {
        format!(", and {more} more")
    } else {
        String::new()
    }
}

fn late_csv(names: &[String], late_cell: impl Fn(usize) -> &'static str) -> String {
    let mut text = format!("{}\n", names.join(","));
    let ones = vec!["1"; names.len()].join(",");
    for _ in 0..SAMPLE_ROWS {
        writeln!(text, "{ones}").unwrap();
    }
    let late: Vec<&str> = (0..names.len()).map(late_cell).collect();
    writeln!(text, "{}", late.join(",")).unwrap();
    text
}

fn marker_csv(names: &[String]) -> String {
    let mut text = format!("{}\n", names.join(","));
    writeln!(text, "{}", vec!["1"; names.len()].join(",")).unwrap();
    writeln!(text, "{}", vec!["NA"; names.len()].join(",")).unwrap();
    text
}

fn converted(input: &Path) -> (Vec<String>, Vec<NoteDetail>) {
    let options = options_for(OutputFormat::Jsonl);
    let report = convert(input, &input.with_extension("jsonl"), &options, |_| {}).unwrap();
    (report.notes, report.note_details)
}

fn note_of(notes: &[String], details: &[NoteDetail], kind: NoteKind) -> (String, NoteDetail) {
    let at = details.iter().position(|d| d.kind == kind).unwrap();
    (notes[at].clone(), details[at].clone())
}

fn late_note(content: String) -> (String, NoteDetail) {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "late.csv", content);
    let (notes, details) = converted(&input);
    note_of(&notes, &details, NoteKind::TypeRecovery)
}

#[test]
fn the_late_type_note_names_twelve_columns_and_counts_the_rest() {
    for (width, more) in [
        (LISTED - 1, 0),
        (LISTED, 0),
        (LISTED + 1, 1),
        (LISTED + 8, 8),
    ] {
        let columns = names(width);
        let (text, detail) = late_note(late_csv(&columns, |_| "x"));
        let listed = listed(&columns, "");
        assert!(
            text.starts_with(&format!("Read columns {listed}")),
            "{text}"
        );
        assert_eq!(text.contains(", and "), more > 0, "{width}: {text}");
        if more > 0 {
            assert!(
                text.starts_with(&format!("Read columns {listed}, and {more} more as text")),
                "{width}: {text}"
            );
            assert!(!text.contains(&format!("'c{LISTED}'")), "{text}");
        }
        assert_eq!(detail.columns, columns);
    }
}

#[test]
fn the_late_type_note_cuts_long_names_and_keeps_every_column_in_the_detail() {
    let columns = long_names(3);
    let (text, detail) = late_note(late_csv(&columns, |_| "x"));
    let cut = format!("'{}…'", &columns[0][..40]);
    assert!(text.contains(&cut), "{text}");
    assert!(!text.contains(&columns[0][..41]), "{text}");
    assert!(text.len() < 600, "{} bytes", text.len());
    assert_eq!(detail.columns, columns);
}

#[test]
fn the_late_marker_pairs_stop_at_twelve_then_count_the_rest() {
    for (width, more) in [(LISTED, 0), (LISTED + 1, 1), (LISTED + 8, 8)] {
        let columns = names(width);
        let (text, _) = late_note(late_csv(&columns, |_| "NA"));
        let pairs = listed(&columns, "'NA' in column ");
        let tail = remainder(more);
        assert!(
            text.contains(&format!("rejected values: {pairs}{tail}. Iqleb keeps")),
            "{width}: {text}"
        );
    }
}

#[test]
fn the_late_marker_pairs_count_only_marker_columns() {
    let columns = names(20);
    let (text, detail) = late_note(late_csv(&columns, |i| if i < 13 { "NA" } else { "x" }));
    assert!(text.contains("and 8 more as text"), "{text}");
    assert!(text.contains(", and 1 more. Iqleb keeps"), "{text}");
    assert_eq!(detail.columns, columns);
}

#[test]
fn the_marker_summary_names_twelve_columns_and_keeps_every_column_in_the_detail() {
    for (rest, more) in [
        (LISTED - 1, 0),
        (LISTED, 0),
        (LISTED + 1, 1),
        (LISTED + 8, 8),
        (LISTED + 13, 13),
    ] {
        let columns = names(5 + rest);
        let dir = tempfile::tempdir().unwrap();
        let input = write_file(dir.path(), "summary.csv", marker_csv(&columns));
        let (notes, details) = converted(&input);
        let summary = details
            .iter()
            .position(|d| d.count == Some(rest as u64))
            .unwrap();
        let text = &notes[summary];
        let first = listed(&columns[5..], "");
        let tail = remainder(more);
        assert!(
            text.contains(&format!("(first: {first}{tail});")),
            "{rest}: {text}"
        );
        assert_eq!(details[summary].columns, columns[5..], "{rest}");
    }
}

#[test]
fn the_marker_notes_cut_long_names() {
    let columns = long_names(7);
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "long.csv", marker_csv(&columns));
    let (notes, details) = converted(&input);
    let cut = |c: &String| format!("'{}…'", &c[..40]);
    assert!(notes[0].contains(&cut(&columns[0])), "{}", notes[0]);
    assert!(!notes[0].contains(&columns[0][..41]), "{}", notes[0]);
    let summary = notes.last().unwrap();
    assert!(summary.contains(&cut(&columns[5])), "{summary}");
    assert!(!summary.contains(&columns[5][..41]), "{summary}");
    assert_eq!(details[0].columns, [columns[0].clone()]);
}

fn formula_book(dir: &Path, columns: &[String]) -> std::path::PathBuf {
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    for (at, name) in columns.iter().enumerate() {
        sheet.write_string(0, at as u16, name).unwrap();
        sheet.write_formula(1, at as u16, "=1+1").unwrap();
    }
    let path = dir.join("formulas.xlsx");
    book.save(&path).unwrap();
    path
}

#[test]
fn the_formula_note_names_twelve_columns_and_counts_the_rest() {
    for (width, more) in [
        (LISTED - 1, 0),
        (LISTED, 0),
        (LISTED + 1, 1),
        (LISTED + 8, 8),
    ] {
        let columns = names(width);
        let dir = tempfile::tempdir().unwrap();
        let book = formula_book(dir.path(), &columns);
        let info = inspect(&book, None).unwrap();
        let (text, detail) = note_of(
            &info.notes,
            &info.note_details,
            NoteKind::UncalculatedFormulas,
        );
        let listed = listed(&columns, "");
        let tail = remainder(more);
        assert!(
            text.starts_with(&format!("columns {listed}{tail}: ")),
            "{width}: {text}"
        );
        assert!(
            text.contains(&format!("{width} formula cells were")),
            "{text}"
        );
        assert_eq!(detail.columns, columns);
    }
}

#[test]
fn the_formula_note_cuts_long_names() {
    let columns = long_names(2);
    let dir = tempfile::tempdir().unwrap();
    let book = formula_book(dir.path(), &columns);
    let info = inspect(&book, None).unwrap();
    let text = &info.notes[0];
    assert!(
        text.contains(&format!("'{}…'", &columns[0][..40])),
        "{text}"
    );
    assert!(!text.contains(&columns[0][..41]), "{text}");
    assert_eq!(info.note_details[0].columns, columns);
}

#[test]
fn the_late_marker_pairs_cut_long_names() {
    let columns = long_names(2);
    let (text, _) = late_note(late_csv(&columns, |_| "NA"));
    let cut = format!("'NA' in column '{}…'", &columns[0][..40]);
    assert!(text.contains(&cut), "{text}");
    assert!(!text.contains(&columns[0][..41]), "{text}");
}
