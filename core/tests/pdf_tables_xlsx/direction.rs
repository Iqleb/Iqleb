use iqleb_core::{NoteKind, OutputFormat};

use super::support::{grid_of, read_sheets, to_format, to_xlsx, write_grid_pdf};

fn drawn(logical: &str) -> String {
    if logical.chars().any(char::is_alphabetic) {
        logical.chars().rev().collect()
    } else {
        logical.to_owned()
    }
}

fn drawn_rows(rows: &[[&str; 3]]) -> Vec<Vec<String>> {
    rows.iter()
        .map(|row| row.iter().map(|cell| drawn(cell)).collect())
        .collect()
}

pub(super) fn write_drawn(
    directory: &tempfile::TempDir,
    name: &str,
    rows: &[[&str; 3]],
) -> std::path::PathBuf {
    let drawn = drawn_rows(rows);
    let borrowed: Vec<Vec<&str>> = drawn
        .iter()
        .map(|row| row.iter().map(String::as_str).collect())
        .collect();
    let slices: Vec<&[&str]> = borrowed.iter().map(Vec::as_slice).collect();
    write_grid_pdf(directory, name, &slices)
}

#[test]
fn an_arabic_table_keeps_logical_column_order_and_records_the_direction() {
    let directory = tempfile::tempdir().unwrap();
    let input = write_drawn(
        &directory,
        "arabic.pdf",
        &[
            ["جيم", "باء", "ألف"],
            ["ثاء", "تاء", "دال"],
            ["ذال", "راء", "زاي"],
        ],
    );
    let (report, output) = to_xlsx(&input);
    let report = report.expect("converts");
    let sheets = read_sheets(&output);
    assert_eq!(
        grid_of(&sheets[0], 3, 3)[0],
        ["ألف", "باء", "جيم"],
        "the rightmost column on the page is the first column"
    );
    assert_eq!(report.note_details[0].kind, NoteKind::PdfTablesDetected);
    assert!(
        report.notes[0].contains("right to left, columns in logical order"),
        "{}",
        report.notes[0]
    );
}

#[test]
fn a_hebrew_table_keeps_logical_column_order() {
    let directory = tempfile::tempdir().unwrap();
    let input = write_drawn(
        &directory,
        "hebrew.pdf",
        &[
            ["שלוש", "שניים", "אחד"],
            ["שש", "חמש", "ארבע"],
            ["תשע", "שמונה", "שבע"],
        ],
    );
    let (report, output) = to_xlsx(&input);
    report.expect("converts");
    assert_eq!(
        grid_of(&read_sheets(&output)[0], 3, 3)[0],
        ["אחד", "שניים", "שלוש"]
    );
}

#[test]
fn a_left_to_right_table_keeps_the_page_order() {
    let directory = tempfile::tempdir().unwrap();
    let input = write_grid_pdf(
        &directory,
        "latin.pdf",
        &[&["a", "b", "c"], &["d", "e", "f"], &["g", "h", "i"]],
    );
    let (report, output) = to_xlsx(&input);
    let report = report.expect("converts");
    assert_eq!(grid_of(&read_sheets(&output)[0], 3, 3)[0], ["a", "b", "c"]);
    assert!(
        report.notes[0].contains("left to right"),
        "{}",
        report.notes[0]
    );
}

#[test]
fn arabic_words_with_numeric_columns_are_still_a_right_to_left_table() {
    let directory = tempfile::tempdir().unwrap();
    let input = write_drawn(
        &directory,
        "statement.pdf",
        &[
            ["البند", "٢٠٢٤", "٢٠٢٣"],
            ["الربح", "١٢٠٤", "١١٠٠"],
            ["الكلفة", "٨٠", "٧٥"],
        ],
    );
    let (report, output) = to_xlsx(&input);
    let report = report.expect("converts");
    assert_eq!(
        grid_of(&read_sheets(&output)[0], 3, 3)[1],
        ["١١٠٠", "١٢٠٤", "الربح"]
    );
    assert!(
        report.notes[0].contains("right to left"),
        "{}",
        report.notes[0]
    );
}

const ARABIC: [[&str; 3]; 3] = [
    ["جيم", "باء", "ألف"],
    ["ثاء", "تاء", "دال"],
    ["ذال", "راء", "زاي"],
];
const HEBREW: [[&str; 3]; 3] = [
    ["שלוש", "שניים", "אחד"],
    ["שש", "חמש", "ארבע"],
    ["תשע", "שמונה", "שבע"],
];

fn logical_text(rows: &[[&str; 3]], separator: &str) -> String {
    let mut text = ["c1", "c2", "c3"].join(separator) + "\n";
    for [third, second, first] in rows {
        text += &([*first, *second, *third].join(separator) + "\n");
    }
    text
}

fn converted(rows: &[[&str; 3]], to: OutputFormat) -> (tempfile::TempDir, std::path::PathBuf) {
    let directory = tempfile::tempdir().unwrap();
    let input = write_drawn(&directory, "table.pdf", rows);
    let (report, output) = to_format(&input, to, None);
    report.unwrap_or_else(|error| panic!("{to:?}: {error}"));
    (directory, output)
}

#[test]
fn arabic_and_hebrew_tables_keep_logical_text_and_columns_in_delimited_text() {
    for rows in [&ARABIC, &HEBREW] {
        for (to, separator) in [
            (OutputFormat::Csv, ","),
            (OutputFormat::Tsv, "\t"),
            (OutputFormat::Psv, "|"),
        ] {
            let (_directory, output) = converted(rows, to);
            assert_eq!(
                std::fs::read_to_string(output).unwrap(),
                logical_text(rows, separator),
                "{to:?}"
            );
        }
    }
}

#[test]
fn arabic_and_hebrew_tables_keep_logical_text_and_columns_in_typed_formats() {
    for rows in [&ARABIC, &HEBREW] {
        for to in [
            OutputFormat::Json,
            OutputFormat::Jsonl,
            OutputFormat::Parquet,
            OutputFormat::Arrow,
        ] {
            let (_directory, output) = converted(rows, to);
            let (report, text) = to_format(&output, OutputFormat::Csv, None);
            report.unwrap_or_else(|error| panic!("{to:?}: {error}"));
            assert_eq!(
                std::fs::read_to_string(text).unwrap(),
                logical_text(rows, ","),
                "{to:?}"
            );
        }
    }
}

#[test]
fn arabic_and_hebrew_tables_keep_logical_text_and_columns_in_an_ods_sheet() {
    for rows in [&ARABIC, &HEBREW] {
        let (_directory, output) = converted(rows, OutputFormat::Ods);
        let (report, text) = to_format(&output, OutputFormat::Csv, None);
        report.expect("the sheet converts");
        let expected = logical_text(rows, ",");
        let (_, grid) = expected.split_once('\n').unwrap();
        assert_eq!(std::fs::read_to_string(text).unwrap(), grid);
    }
}
