use super::support::*;
use crate::common::parquet_footer::parquet_bytes;
use crate::common::write_file;
use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat, SheetSelector};
use std::io::Write;
use std::path::{Path, PathBuf};

const GRID_DATA_ROWS: usize = 1_048_575;

fn write_numbers_csv(dir: &Path, rows: usize) -> PathBuf {
    write_padded_numbers_csv(dir, rows, 0, "")
}

fn write_padded_numbers_csv(dir: &Path, rows: usize, blank_columns: usize, quote: &str) -> PathBuf {
    let path = dir.join("rows.csv");
    let mut out = std::io::BufWriter::new(std::fs::File::create(&path).unwrap());
    let header: String = (0..blank_columns)
        .map(|c| format!(",{quote}blank{c}{quote}"))
        .collect();
    let blanks = ",".repeat(blank_columns);
    writeln!(out, "n{header}").unwrap();
    for n in 0..rows {
        writeln!(out, "{n}{blanks}").unwrap();
    }
    out.flush().unwrap();
    path
}

fn write_numbers_parquet(dir: &Path, rows: usize) -> PathBuf {
    use arrow::array::{ArrayRef, Int64Array, RecordBatch};
    use std::sync::Arc;

    let path = dir.join("rows.parquet");
    let batch = RecordBatch::try_from_iter(vec![(
        "n",
        Arc::new(Int64Array::from(vec![0i64; rows])) as ArrayRef,
    )])
    .unwrap();
    std::fs::write(&path, parquet_bytes(&batch, None)).unwrap();
    path
}

fn row_limit(error: IqlebError) -> (u64, bool) {
    match error {
        IqlebError::ExcelRowLimit { rows, at_least } => (rows, at_least),
        other => panic!("expected ExcelRowLimit, got {other}"),
    }
}

#[test]
fn the_last_row_the_grid_holds_is_written_and_read_back() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_numbers_csv(dir.path(), GRID_DATA_ROWS);
    let output = dir.path().join("rows.ods");

    let report = convert(&input, &output, &options(OutputFormat::Ods), |_| {}).unwrap();
    assert_eq!(report.rows, GRID_DATA_ROWS as u64);

    let back = dir.path().join("back.csv");
    let report = convert(&output, &back, &options(OutputFormat::Csv), |_| {}).unwrap();
    assert_eq!(report.rows, GRID_DATA_ROWS as u64);
    assert!(std::fs::read_to_string(back)
        .unwrap()
        .ends_with(&format!("\n{}\n", GRID_DATA_ROWS - 1)));
}

#[test]
fn one_row_past_the_grid_is_refused_from_a_known_total_before_the_destination_is_touched() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_numbers_parquet(dir.path(), GRID_DATA_ROWS + 1);
    let output = dir.path().join("rows.ods");
    std::fs::write(&output, KEPT).unwrap();

    let error = convert(&input, &output, &options(OutputFormat::Ods), |_| {}).unwrap_err();

    assert_eq!(
        error.to_string(),
        "Excel sheets hold up to 1,048,576 rows including the header row, so at most 1,048,575 data rows; this file has 1,048,576 data rows. Continue on further .xlsx sheets (--split-rows on the command line), or convert to CSV or JSONL instead."
    );
    assert_eq!(error.kind(), "excel-row-limit");
    assert_eq!(row_limit(error), (GRID_DATA_ROWS as u64 + 1, false));
    assert_eq!(std::fs::read_to_string(&output).unwrap(), KEPT);
}

#[test]
fn one_row_past_the_grid_is_refused_from_a_streaming_source_with_a_lower_bound() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_numbers_csv(dir.path(), GRID_DATA_ROWS + 1);
    let output = dir.path().join("rows.ods");

    let error = convert(&input, &output, &options(OutputFormat::Ods), |_| {}).unwrap_err();

    let message = error.to_string();
    assert!(message.contains("this file has at least 1,04"), "{message}");
    let (rows, at_least) = row_limit(error);
    assert!(at_least);
    assert!(rows > GRID_DATA_ROWS as u64 && rows <= GRID_DATA_ROWS as u64 + 1);
    assert!(!output.exists());
}

#[test]
fn a_streaming_source_several_batches_past_the_grid_reports_the_rows_it_saw() {
    let dir = tempfile::tempdir().unwrap();
    let total = 3 * GRID_DATA_ROWS;
    let input = write_padded_numbers_csv(dir.path(), total, 16, "\"");
    let output = dir.path().join("rows.ods");

    let error = convert(&input, &output, &options(OutputFormat::Ods), |_| {}).unwrap_err();

    let fields = error.fields();
    let (rows, at_least) = row_limit(error);
    assert!(at_least);
    assert!(rows > GRID_DATA_ROWS as u64 + 1, "{rows}");
    assert!(rows <= total as u64, "{rows}");
    assert!(fields.contains(&("rows", rows.to_string())));
    assert!(fields.contains(&("atLeast", "true".to_string())));
    assert!(!output.exists());
}

#[test]
fn unquoted_text_past_the_grid_is_refused_while_its_lines_are_counted() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_padded_numbers_csv(dir.path(), 3 * GRID_DATA_ROWS, 16, "");
    for (to, name) in [(OutputFormat::Ods, "a.ods"), (OutputFormat::Xlsx, "a.xlsx")] {
        let output = dir.path().join(name);
        let error = convert(&input, &output, &options(to), |_| {}).unwrap_err();
        assert_eq!(row_limit(error), (GRID_DATA_ROWS as u64 + 1, true));
        assert!(!output.exists());
    }
}

#[test]
fn a_table_past_the_grid_converts_to_every_non_excel_target_with_all_its_rows() {
    let dir = tempfile::tempdir().unwrap();
    let total = GRID_DATA_ROWS as u64 + 1;
    let known_total = write_numbers_parquet(dir.path(), GRID_DATA_ROWS + 1);
    let streaming = write_numbers_csv(dir.path(), GRID_DATA_ROWS + 1);

    for (input, to, name) in [
        (&known_total, OutputFormat::Csv, "known.csv"),
        (&known_total, OutputFormat::Parquet, "known.parquet"),
        (&known_total, OutputFormat::Jsonl, "known.jsonl"),
        (&streaming, OutputFormat::Parquet, "streaming.parquet"),
        (&streaming, OutputFormat::Jsonl, "streaming.jsonl"),
    ] {
        let output = dir.path().join(name);
        let report = convert(input, &output, &options(to), |_| {}).unwrap();
        assert_eq!(report.rows, total, "{name}");
        assert!(output.exists(), "{name}");
    }
    let csv = std::fs::read_to_string(dir.path().join("known.csv")).unwrap();
    assert_eq!(csv.lines().count() as u64, total + 1);
}

#[test]
fn a_header_only_table_and_a_table_of_one_row_are_written() {
    let dir = tempfile::tempdir().unwrap();
    let header_only = write_file(dir.path(), "header.csv", "a,b\n");
    let (ods, report) = to_ods(&header_only);
    assert_eq!(report.rows, 0);
    assert!(ods.exists());

    let one = write_file(dir.path(), "one.csv", "a,b\n1,2\n");
    let (_, report) = to_ods(&one);
    assert_eq!(report.rows, 1);
}

#[test]
fn only_the_sheet_over_the_grid_is_refused_when_each_table_is_its_own_file() {
    use rusqlite::Connection;

    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("shop.sqlite");
    let conn = Connection::open(&db).unwrap();
    conn.execute_batch(&format!(
        "CREATE TABLE small (n INTEGER); INSERT INTO small VALUES (1);
         CREATE TABLE big (n INTEGER);
         WITH RECURSIVE r(n) AS (SELECT 0 UNION ALL SELECT n + 1 FROM r WHERE n < {})
         INSERT INTO big SELECT n FROM r;",
        GRID_DATA_ROWS
    ))
    .unwrap();
    conn.close().unwrap();

    let convert_table = |name: &str| {
        let output = iqleb_core::sheet_output_path(&db, name, OutputFormat::Ods);
        let options = ConvertOptions {
            to: OutputFormat::Ods,
            sheet: Some(SheetSelector::Name(name.to_string())),
            ..Default::default()
        };
        (convert(&db, &output, &options, |_| {}), output)
    };
    let (small, small_output) = convert_table("small");
    small.unwrap();
    assert!(small_output.exists());
    let (big, big_output) = convert_table("big");
    assert_eq!(row_limit(big.unwrap_err()).0, GRID_DATA_ROWS as u64 + 1);
    assert!(!big_output.exists());
}

#[test]
fn the_column_limit_is_written_and_read_back_and_one_more_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let wide = |columns: usize, name: &str| {
        let header: Vec<String> = (0..columns).map(|n| format!("c{n}")).collect();
        let row = vec!["1"; columns];
        write_file(
            dir.path(),
            name,
            format!("{}\n{}\n", header.join(","), row.join(",")),
        )
    };

    let (ods, _) = to_ods(&wide(16_384, "fits.csv"));
    let back = dir.path().join("back.csv");
    let report = convert(&ods, &back, &options(OutputFormat::Csv), |_| {}).unwrap();
    assert_eq!(report.rows, 1);

    let over = wide(16_385, "over.csv");
    let output = dir.path().join("over.ods");
    let error = convert(&over, &output, &options(OutputFormat::Ods), |_| {}).unwrap_err();
    assert!(error.to_string().contains("16,384"), "{error}");
    assert!(!output.exists());
}
