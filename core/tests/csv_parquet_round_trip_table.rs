use crate::common::options::options_for;
use crate::common::{inspect, write_file};
use iqleb_core::{convert, ColumnType, ConvertOptions, CsvOptions, NoteKind, OutputFormat};
use std::path::Path;

const ZONE: &[NoteKind] = &[NoteKind::TimestampZoneDropped];
const DECIMAL: &[NoteKind] = &[NoteKind::DecimalPrecision];
const NONE: &[NoteKind] = &[];

struct Row {
    cells: &'static [&'static str],
    parquet: &'static str,
    back: &'static [&'static str],
    notes: &'static [NoteKind],
}

const fn row(
    cells: &'static [&'static str],
    parquet: &'static str,
    back: &'static [&'static str],
    notes: &'static [NoteKind],
) -> Row {
    Row {
        cells,
        parquet,
        back,
        notes,
    }
}

const TABLE: &[Row] = &[
    row(
        &["2024-03-15T12:34:56Z"; 2],
        "Timestamp(µs)",
        &["2024-03-15T12:34:56"; 2],
        ZONE,
    ),
    row(
        &["2024-03-15T12:34:56z"; 2],
        "Timestamp(µs)",
        &["2024-03-15T12:34:56"; 2],
        ZONE,
    ),
    row(
        &["2024-03-15 12:34:56Z"; 2],
        "Timestamp(µs)",
        &["2024-03-15T12:34:56"; 2],
        ZONE,
    ),
    row(
        &["2024-03-15T12:34:56+00:00"; 2],
        "Timestamp(µs)",
        &["2024-03-15T12:34:56"; 2],
        ZONE,
    ),
    row(
        &["2024-03-15 12:34:56"; 2],
        "Timestamp(µs)",
        &["2024-03-15T12:34:56"; 2],
        NONE,
    ),
    row(
        &["2024-03-15 12:34"; 2],
        "Timestamp(µs)",
        &["2024-03-15T12:34:00"; 2],
        NONE,
    ),
    row(
        &["2024-03-15T12:34:56.500Z"; 2],
        "Timestamp(µs)",
        &["2024-03-15T12:34:56.500"; 2],
        ZONE,
    ),
    row(
        &["2024-03-15", "2024-03-16 10:00:00"],
        "Timestamp(µs)",
        &["2024-03-15T00:00:00", "2024-03-16T10:00:00"],
        NONE,
    ),
    row(
        &["2024-03-15T12:34:56"; 2],
        "Timestamp(µs)",
        &["2024-03-15T12:34:56"; 2],
        NONE,
    ),
    row(
        &["2024-03-15T12:34:56.123456"; 2],
        "Timestamp(µs)",
        &["2024-03-15T12:34:56.123456"; 2],
        NONE,
    ),
    row(
        &["2024-03-15T12:34:56.500"; 2],
        "Timestamp(µs)",
        &["2024-03-15T12:34:56.500"; 2],
        NONE,
    ),
    row(&["2024-03-15"; 2], "Date32", &["2024-03-15"; 2], NONE),
    row(
        &["2024-03-15T12:34:56+02:00"; 2],
        "Utf8",
        &["2024-03-15T12:34:56+02:00"; 2],
        NONE,
    ),
    row(
        &["2024-03-15T12:34:56[America/New_York]"; 2],
        "Utf8",
        &["2024-03-15T12:34:56[America/New_York]"; 2],
        NONE,
    ),
    row(
        &["2024-03-15T12:34:56.1234567"; 2],
        "Utf8",
        &["2024-03-15T12:34:56.1234567"; 2],
        NONE,
    ),
    row(
        &["2024-03-15T12:34:56Z", "2024-03-15T12:34:56+02:00"],
        "Utf8",
        &["2024-03-15T12:34:56Z", "2024-03-15T12:34:56+02:00"],
        NONE,
    ),
    row(
        &["9278.40", "1.50", "0.50"],
        "Float64",
        &["9278.4", "1.5", "0.5"],
        NONE,
    ),
    row(&["5.", ".5"], "Float64", &["5.0", "0.5"], NONE),
    row(
        &["1e3", "1E3", "1e+3", "1.5e-3"],
        "Float64",
        &["1000.0", "1000.0", "1000.0", "0.0015"],
        NONE,
    ),
    row(&["1e22", "1e-7"], "Float64", &["1e22", "1e-7"], NONE),
    row(&["+2.5"; 2], "Float64", &["2.5"; 2], NONE),
    row(&["1", "2.50"], "Float64", &["1.0", "2.5"], NONE),
    row(&["-0"; 2], "Int64", &["0"; 2], NONE),
    row(&["-0.0"; 2], "Float64", &["-0.0"; 2], NONE),
    row(&["TRUE", "True"], "Boolean", &["true", "true"], NONE),
    row(&["true", "false"], "Boolean", &["true", "false"], NONE),
    row(&["yes", "t"], "Utf8", &["yes", "t"], NONE),
    row(
        &["NaN", "nan", "NAN"],
        "Float64",
        &["NaN", "NaN", "NaN"],
        NONE,
    ),
    row(
        &["inf", "INF", "Infinity"],
        "Float64",
        &["inf", "inf", "inf"],
        NONE,
    ),
    row(&["-inf"; 2], "Float64", &["-inf"; 2], NONE),
    row(
        &["007", "+5", "+007", "00.5"],
        "Utf8",
        &["007", "+5", "+007", "00.5"],
        NONE,
    ),
    row(&["\"007\""; 2], "Utf8", &["007"; 2], NONE),
    row(
        &[
            "9223372036854775807",
            "9007199254740993",
            "123456789012345678",
        ],
        "Int64",
        &[
            "9223372036854775807",
            "9007199254740993",
            "123456789012345678",
        ],
        NONE,
    ),
    row(
        &["9223372036854775808", "18446744073709551616"],
        "Utf8",
        &["9223372036854775808", "18446744073709551616"],
        NONE,
    ),
    row(
        &["\"1,234\"", "\"1,234.50\""],
        "Utf8",
        &["\"1,234\"", "\"1,234.50\""],
        NONE,
    ),
    row(&["\"5\""; 2], "Int64", &["5"; 2], NONE),
    row(&["\"9278.40\""; 2], "Float64", &["9278.4"; 2], NONE),
    row(
        &["\"2024-03-15T12:34:56Z\""; 2],
        "Timestamp(µs)",
        &["2024-03-15T12:34:56"; 2],
        ZONE,
    ),
    row(&["1", "\"\""], "Int64", &["1", "\"\""], NONE),
    row(&["a", "\"\""], "Utf8", &["a", "\"\""], NONE),
    row(&["NA", "N/A", "null"], "Utf8", &["NA", "N/A", "null"], NONE),
    row(
        &["99999999999999.99", "0.1000000000000000055511151231257827"],
        "Float64",
        &["99999999999999.98", "0.1"],
        DECIMAL,
    ),
];

fn csv_text(cells: &[&str]) -> String {
    let mut text = String::from("v\n");
    for cell in cells {
        text.push_str(cell);
        text.push('\n');
    }
    text
}

fn cells_of(csv: &str) -> Vec<String> {
    csv.lines()
        .skip(1)
        .map(
            |line| match line.strip_prefix('"').and_then(|l| l.strip_suffix('"')) {
                Some(inner) => inner.replace("\"\"", "\""),
                None => line.to_string(),
            },
        )
        .collect()
}

fn written(cell: &str) -> String {
    if cell.is_empty() || cell.contains([',', '"']) {
        format!("\"{}\"", cell.replace('"', "\"\""))
    } else {
        cell.to_string()
    }
}

fn round_trip(dir: &Path, cells: &[&str], csv: CsvOptions) -> (String, String, Vec<NoteKind>) {
    let input = write_file(dir, "in.csv", csv_text(cells));
    let parquet = dir.join("mid.parquet");
    let options = ConvertOptions {
        to: OutputFormat::Parquet,
        csv,
        ..Default::default()
    };
    let report = convert(&input, &parquet, &options, |_| {}).unwrap();
    let parquet_type = inspect(&parquet).columns[0].arrow_type.clone();
    let back = dir.join("back.csv");
    let options = options_for(OutputFormat::Csv);
    convert(&parquet, &back, &options, |_| {}).unwrap();
    let kinds = report
        .note_details
        .iter()
        .map(|detail| detail.kind)
        .collect();
    (parquet_type, std::fs::read_to_string(back).unwrap(), kinds)
}

#[test]
fn every_row_of_the_round_trip_table_keeps_its_parquet_type_output_text_and_notes() {
    let dir = tempfile::tempdir().unwrap();
    for row in TABLE {
        let (parquet, back, notes) = round_trip(dir.path(), row.cells, CsvOptions::default());
        assert_eq!(parquet, row.parquet, "{:?}", row.cells);
        assert_eq!(back, csv_text(row.back), "{:?}", row.cells);
        assert_eq!(notes, row.notes, "{:?}", row.cells);
    }
}

#[test]
fn all_strings_writes_every_cell_of_the_table_back_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let csv = CsvOptions {
        all_strings: true,
        ..Default::default()
    };
    for row in TABLE {
        let (parquet, back, notes) = round_trip(dir.path(), row.cells, csv.clone());
        assert_eq!(parquet, "Utf8", "{:?}", row.cells);
        let cells: Vec<String> = cells_of(&csv_text(row.cells))
            .iter()
            .map(|c| written(c))
            .collect();
        let expected = csv_text(&cells.iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!(back, expected, "{:?}", row.cells);
        assert_eq!(notes, NONE, "{:?}", row.cells);
    }
}

#[test]
fn a_column_declared_text_writes_its_cells_back_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let csv = CsvOptions {
        column_types: vec![("v".to_string(), ColumnType::Text)],
        ..Default::default()
    };
    for row in TABLE {
        let (parquet, back, _) = round_trip(dir.path(), row.cells, csv.clone());
        assert_eq!(parquet, "Utf8", "{:?}", row.cells);
        let cells: Vec<String> = cells_of(&csv_text(row.cells))
            .iter()
            .map(|c| written(c))
            .collect();
        let expected = csv_text(&cells.iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!(back, expected, "{:?}", row.cells);
    }
}

#[test]
fn an_unquoted_empty_cell_reads_back_as_an_empty_cell_in_typed_and_text_columns() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "in.csv", "n,t\n1,a\n,\n");
    let parquet = dir.path().join("mid.parquet");
    let options = options_for(OutputFormat::Parquet);
    convert(&input, &parquet, &options, |_| {}).unwrap();
    let types: Vec<String> = inspect(&parquet)
        .columns
        .iter()
        .map(|column| column.arrow_type.clone())
        .collect();
    assert_eq!(types, ["Int64", "Utf8"]);
    let back = dir.path().join("back.csv");
    let options = options_for(OutputFormat::Csv);
    convert(&parquet, &back, &options, |_| {}).unwrap();
    assert_eq!(std::fs::read_to_string(back).unwrap(), "n,t\n1,a\n,\n");
}
