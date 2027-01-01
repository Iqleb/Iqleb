use calamine::{open_workbook, Data, DataType as _, Reader, Xlsx};
use iqleb_core::{
    convert, ColumnType, ConvertOptions, ConvertReport, CsvOptions, IqlebError, NoteKind,
    OutputFormat,
};
use std::path::Path;

fn options(all_strings: bool) -> ConvertOptions {
    ConvertOptions {
        to: OutputFormat::Xlsx,
        csv: CsvOptions {
            all_strings,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn try_xlsx(dir: &Path, text: &str, all_strings: bool) -> Result<ConvertReport, IqlebError> {
    let input = dir.join("in.csv");
    std::fs::write(&input, text).unwrap();
    convert(&input, &dir.join("out.xlsx"), &options(all_strings), |_| {})
}

fn read_back(dir: &Path) -> (Vec<Vec<Data>>, Vec<String>) {
    let mut book: Xlsx<_> = open_workbook(dir.join("out.xlsx")).unwrap();
    let name = book.sheet_names()[0].clone();
    let values = book.worksheet_range(&name).unwrap();
    let formulas = book.worksheet_formula(&name).unwrap();
    (
        values.rows().skip(1).map(|row| row.to_vec()).collect(),
        formulas.used_cells().map(|(_, _, f)| f.clone()).collect(),
    )
}

fn xlsx(text: &str, all_strings: bool) -> (ConvertReport, Vec<Vec<Data>>) {
    let dir = tempfile::tempdir().unwrap();
    let report = try_xlsx(dir.path(), text, all_strings).unwrap();
    let (rows, formulas) = read_back(dir.path());
    assert!(formulas.iter().all(String::is_empty), "{formulas:?}");
    (report, rows)
}

fn column(text: &str, all_strings: bool) -> (ConvertReport, Vec<Data>) {
    let (report, rows) = xlsx(text, all_strings);
    (report, rows.into_iter().map(|row| row[0].clone()).collect())
}

fn texts(values: &[&str]) -> Vec<Data> {
    values.iter().map(|v| Data::String(v.to_string())).collect()
}

fn precision_notes(report: &ConvertReport, kind: NoteKind) -> Vec<(Vec<String>, Option<u64>)> {
    report
        .note_details
        .iter()
        .filter(|d| d.kind == kind)
        .map(|d| (d.columns.clone(), d.count))
        .collect()
}

#[test]
fn leading_zero_codes_stay_exact_text() {
    for all_strings in [false, true] {
        let (report, cells) = column("zip\n00123\n\"00456\"\n007\n0\n", all_strings);
        assert_eq!(cells, texts(&["00123", "00456", "007", "0"]));
        assert!(report.notes.is_empty(), "{:?}", report.notes);
    }
}

#[test]
fn identifiers_past_int64_stay_exact_text() {
    let (report, cells) = column(
        "id\n12345678901234567890\n123456789012345678901\n9223372036854775808\n",
        false,
    );
    assert_eq!(
        cells,
        texts(&[
            "12345678901234567890",
            "123456789012345678901",
            "9223372036854775808"
        ])
    );
    assert!(report.notes.is_empty(), "{:?}", report.notes);
}

#[test]
fn integers_of_more_than_15_digits_are_text_cells_with_a_note() {
    let (report, cells) = column(
        "id\n123\n999999999999999\n-999999999999999\n1000000000000000\n-9007199254740993\n",
        false,
    );
    assert_eq!(
        cells,
        vec![
            Data::Float(123.0),
            Data::Float(999_999_999_999_999.0),
            Data::Float(-999_999_999_999_999.0),
            Data::String("1000000000000000".to_string()),
            Data::String("-9007199254740993".to_string()),
        ]
    );
    assert_eq!(
        precision_notes(&report, NoteKind::NumbersAsText),
        [(vec!["id".to_string()], Some(2))]
    );
    assert!(precision_notes(&report, NoteKind::IntegerPrecision).is_empty());
}

#[test]
fn sixteen_digit_identifiers_keep_their_digits() {
    let (report, cells) = column("card\n4111111111111111\n1234567890123456\n", false);
    assert_eq!(cells, texts(&["4111111111111111", "1234567890123456"]));
    assert_eq!(
        precision_notes(&report, NoteKind::NumbersAsText),
        [(vec!["card".to_string()], Some(2))]
    );
}

#[test]
fn a_column_of_digit_e_digit_codes_stays_text() {
    let (report, cells) = column("part\n1E5\n2e3\n\n12\n", false);
    assert_eq!(cells, texts(&["1E5", "2e3", "12"]));
    assert_eq!(
        precision_notes(&report, NoteKind::NumbersAsText),
        [(vec!["part".to_string()], Some(3))]
    );
}

#[test]
fn exponent_text_with_a_point_or_sign_is_a_number_cell() {
    for text in ["v\n1.5E10\n2e3\n", "v\n1e-3\n2e3\n", "v\n-1e3\n2e3\n"] {
        let (report, cells) = column(text, false);
        assert!(
            cells.iter().all(|cell| matches!(cell, Data::Float(_))),
            "{text:?}: {cells:?}"
        );
        assert!(report.notes.is_empty(), "{:?}", report.notes);
    }
}

#[test]
fn a_declared_type_wins_over_the_code_reading() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.csv");
    std::fs::write(&input, "part\n1E5\n2e3\n").unwrap();
    let mut options = options(false);
    options.csv.column_types = vec![("part".to_string(), ColumnType::Float64)];
    let report = convert(&input, &dir.path().join("out.xlsx"), &options, |_| {}).unwrap();
    let (rows, _) = read_back(dir.path());
    assert_eq!(rows[0][0], Data::Float(100_000.0));
    assert!(report.notes.is_empty(), "{:?}", report.notes);
}

#[test]
fn decimals_are_numbers_and_lost_digits_add_a_note() {
    let (report, cells) = column("v\n0.1\n1.10\n123456789.123456789\n", false);
    assert_eq!(
        cells,
        vec![
            Data::Float(0.1),
            Data::Float(1.1),
            Data::Float(123_456_789.123_456_79)
        ]
    );
    assert_eq!(
        precision_notes(&report, NoteKind::DecimalPrecision),
        [(vec!["v".to_string()], Some(1))]
    );
}

#[test]
fn comma_decimals_and_thousands_separators_stay_exact_text() {
    let (report, rows) = xlsx(
        "comma,thousands\n\"1,5\",\"1,234.5\"\n\"2,25\",\"12,000\"\n",
        false,
    );
    assert_eq!(
        rows,
        vec![texts(&["1,5", "1,234.5"]), texts(&["2,25", "12,000"])]
    );
    assert!(report.notes.is_empty(), "{:?}", report.notes);
}

#[test]
fn date_and_time_like_text_stays_exact_text() {
    let source = [
        "MAR1",
        "1-2",
        "03/04/2025",
        "13/04/2025",
        "04/13/2025",
        "03/04/25",
        "10:11:12",
        "23:59",
    ];
    for value in source {
        let (report, cells) = column(&format!("v\n{value}\n"), false);
        assert_eq!(cells, texts(&[value]), "{value}");
        assert!(report.notes.is_empty(), "{value}: {:?}", report.notes);
    }
}

#[test]
fn iso_dates_and_timestamps_are_typed_cells_with_the_same_instant() {
    let (report, rows) = xlsx(
        "d,t\n2025-03-04,2025-03-04 10:11:12\n1900-01-01,2025-03-04T10:11:12.5\n",
        false,
    );
    let shown: Vec<Vec<String>> = rows
        .iter()
        .map(|row| {
            row.iter()
                .map(|cell| cell.as_datetime().unwrap().to_string())
                .collect()
        })
        .collect();
    assert_eq!(
        shown,
        [
            ["2025-03-04 00:00:00", "2025-03-04 10:11:12"],
            ["1900-01-01 00:00:00", "2025-03-04 10:11:12.500"]
        ]
    );
    assert!(report.notes.is_empty(), "{:?}", report.notes);
}

#[test]
fn dates_before_1900_are_refused_naming_column_and_value() {
    for value in ["1899-12-31", "1850-01-01"] {
        let dir = tempfile::tempdir().unwrap();
        let error =
            try_xlsx(dir.path(), &format!("born\n2000-01-01\n{value}\n"), false).unwrap_err();
        match error {
            IqlebError::ExcelDateOutOfRange {
                column, value: v, ..
            } => {
                assert_eq!((column.as_str(), v.as_str()), ("born", value));
            }
            other => panic!("{other:?}"),
        }
        assert!(!dir.path().join("out.xlsx").exists());
    }
}

#[test]
fn formula_like_text_stays_a_text_cell() {
    let (report, rows) = xlsx("a,b,c,d,e\n=1+1,+1,@SUM(A1),-x,=HYPERLINK(\"x\")\n", false);
    assert_eq!(
        rows,
        vec![texts(&[
            "=1+1",
            "+1",
            "@SUM(A1)",
            "-x",
            "=HYPERLINK(\"x\")"
        ])]
    );
    assert!(report.notes.is_empty(), "{:?}", report.notes);
}

#[test]
fn empty_text_and_null_are_both_an_empty_cell() {
    for all_strings in [false, true] {
        let (_, rows) = xlsx("a,b\n\"\",x\n,y\n", all_strings);
        assert_eq!(
            rows,
            vec![
                vec![Data::Empty, Data::String("x".into())],
                vec![Data::Empty, Data::String("y".into())]
            ]
        );
    }
}

#[test]
fn true_and_false_in_any_case_are_boolean_cells_other_spellings_stay_text() {
    let (_, cells) = column("b\ntrue\nFALSE\nTrue\n", false);
    assert_eq!(
        cells,
        vec![Data::Bool(true), Data::Bool(false), Data::Bool(true)]
    );
    let (_, cells) = column("b\nyes\nno\nY\n1\n", false);
    assert_eq!(cells, texts(&["yes", "no", "Y", "1"]));
}

#[test]
fn a_cell_at_the_excel_ceiling_is_kept_and_one_more_character_is_refused() {
    let at_limit = "é".repeat(32_767);
    let (_, cells) = column(&format!("v\n{at_limit}\n"), false);
    assert_eq!(cells, texts(&[&at_limit]));

    let dir = tempfile::tempdir().unwrap();
    let error = try_xlsx(
        dir.path(),
        &format!("v\nx\n{}\n", "x".repeat(32_768)),
        false,
    )
    .unwrap_err();
    match error {
        IqlebError::ExcelCellLength {
            column,
            row,
            line,
            length,
            ..
        } => assert_eq!(
            (column.as_str(), row, line, length),
            ("v", 2, Some(3), 32_768)
        ),
        other => panic!("{other:?}"),
    }
    assert!(!dir.path().join("out.xlsx").exists());
}

#[test]
fn all_strings_writes_the_exact_source_text_in_every_cell() {
    let long = "z".repeat(32_767);
    let columns: Vec<(&str, Vec<&str>)> = vec![
        ("zip", vec!["00123", "007"]),
        ("id", vec!["4111111111111111", "9007199254740993"]),
        ("big", vec!["12345678901234567890", "1"]),
        ("exp", vec!["1E5", "2e3"]),
        ("dates", vec!["2025-03-04", "03/04/25"]),
        ("old", vec!["1850-01-01", "1899-12-31"]),
        ("stamp", vec!["2025-03-04T10:11:12.123456", "10:11:12"]),
        ("dec", vec!["1.10", "123456789.123456789"]),
        ("comma", vec!["1,5", "12,000"]),
        ("formula", vec!["=1+1", "@SUM(A1)"]),
        ("sign", vec!["+1", "-1"]),
        ("bool", vec!["TRUE", "false"]),
        ("nan", vec!["NaN", "inf"]),
        ("long", vec![long.as_str(), " padded "]),
    ];
    let mut text = columns
        .iter()
        .map(|(name, _)| *name)
        .collect::<Vec<_>>()
        .join(",");
    for row in 0..2 {
        text.push('\n');
        let cells: Vec<String> = columns
            .iter()
            .map(|(_, values)| format!("\"{}\"", values[row]))
            .collect();
        text.push_str(&cells.join(","));
    }
    text.push('\n');
    let (report, rows) = xlsx(&text, true);
    let expected: Vec<Vec<Data>> = (0..2)
        .map(|row| texts(&columns.iter().map(|(_, v)| v[row]).collect::<Vec<_>>()))
        .collect();
    assert_eq!(rows, expected);
    assert!(report.notes.is_empty(), "{:?}", report.notes);
}
