use arrow::array::{Array, StringArray};
use arrow::compute::cast;
use arrow::datatypes::DataType;
use iqleb_core::{
    convert, inspect_with, ColumnType, ConvertOptions, CsvOptions, IqlebError, NoteKind, UiType,
};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static ENVIRONMENT: Mutex<()> = Mutex::new(());

const SAMPLE: usize = 10_000;

fn typed(columns: &[(&str, ColumnType)]) -> CsvOptions {
    CsvOptions {
        column_types: columns.iter().map(|(n, t)| (n.to_string(), *t)).collect(),
        ..Default::default()
    }
}

fn write(dir: &Path, name: &str, text: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

fn to_parquet(
    input: &Path,
    csv: CsvOptions,
) -> Result<(PathBuf, iqleb_core::ConvertReport), IqlebError> {
    let output = input.with_extension("parquet");
    let options = ConvertOptions {
        csv,
        ..Default::default()
    };
    convert(input, &output, &options, |_| {}).map(|report| (output, report))
}

struct Table {
    types: Vec<DataType>,
    columns: Vec<Vec<Option<String>>>,
}

fn read_parquet(path: &Path) -> Table {
    let builder =
        ParquetRecordBatchReaderBuilder::try_new(std::fs::File::open(path).unwrap()).unwrap();
    let types: Vec<DataType> = builder
        .schema()
        .fields()
        .iter()
        .map(|f| f.data_type().clone())
        .collect();
    let mut columns = vec![Vec::new(); types.len()];
    for batch in builder.build().unwrap() {
        let batch = batch.unwrap();
        for (i, column) in batch.columns().iter().enumerate() {
            let text = cast(column, &DataType::Utf8).unwrap();
            let text = text.as_any().downcast_ref::<StringArray>().unwrap();
            columns[i].extend(text.iter().map(|v| v.map(str::to_owned)));
        }
    }
    Table { types, columns }
}

fn id_file(dir: &Path) -> PathBuf {
    write(
        dir,
        "ids.csv",
        "id,big,qty\n00123,9007199254740993,42\n007,12345678901234567890,7\n0,1,\n",
    )
}

#[test]
fn declared_text_keeps_leading_zeros_and_integers_above_two_to_the_53() {
    let dir = tempfile::tempdir().unwrap();
    let input = id_file(dir.path());
    let csv = typed(&[
        ("id", ColumnType::Text),
        ("big", ColumnType::Text),
        ("qty", ColumnType::Int64),
    ]);
    let (output, report) = to_parquet(&input, csv).unwrap();
    let table = read_parquet(&output);
    assert_eq!(
        table.types,
        vec![DataType::Utf8, DataType::Utf8, DataType::Int64]
    );
    assert_eq!(
        table.columns[0],
        vec![Some("00123".into()), Some("007".into()), Some("0".into())]
    );
    assert_eq!(
        table.columns[1],
        vec![
            Some("9007199254740993".into()),
            Some("12345678901234567890".into()),
            Some("1".into())
        ]
    );
    assert_eq!(
        table.columns[2],
        vec![Some("42".into()), Some("7".into()), None]
    );
    assert!(report.note_details.is_empty(), "{:?}", report.notes);
}

#[test]
fn every_declared_type_becomes_the_parquet_field() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(
        dir.path(),
        "all.csv",
        "t,i,f,b,d,ts\nx,1,1.5,true,2024-01-02,2024-01-02 03:04:05\ny,2,2,False,2024-02-03,2024-02-03 04:05:06\n",
    );
    let csv = typed(&[
        ("t", ColumnType::Text),
        ("i", ColumnType::Int64),
        ("f", ColumnType::Float64),
        ("b", ColumnType::Boolean),
        ("d", ColumnType::Date32),
        ("ts", ColumnType::Timestamp),
    ]);
    let (output, report) = to_parquet(&input, csv).unwrap();
    let table = read_parquet(&output);
    let labels: Vec<String> = table.types.iter().map(|t| t.to_string()).collect();
    assert_eq!(
        labels,
        [
            "Utf8",
            "Int64",
            "Float64",
            "Boolean",
            "Date32",
            "Timestamp(µs)"
        ]
    );
    assert!(report.note_details.is_empty(), "{:?}", report.notes);
}

#[test]
fn declared_text_beats_inference_where_inference_would_round() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "f.csv", "v\n1.10\n2.20\n");
    let (output, _) = to_parquet(&input, typed(&[("v", ColumnType::Text)])).unwrap();
    let table = read_parquet(&output);
    assert_eq!(table.types, vec![DataType::Utf8]);
    assert_eq!(
        table.columns[0],
        vec![Some("1.10".into()), Some("2.20".into())]
    );
}

#[test]
fn declared_type_beats_the_file_wide_text_mode() {
    let dir = tempfile::tempdir().unwrap();
    let input = id_file(dir.path());
    let csv = CsvOptions {
        all_strings: true,
        ..typed(&[("qty", ColumnType::Int64)])
    };
    let (output, _) = to_parquet(&input, csv).unwrap();
    let table = read_parquet(&output);
    assert_eq!(
        table.types,
        vec![DataType::Utf8, DataType::Utf8, DataType::Int64]
    );
}

fn assert_whole_column_text(
    table: &Table,
    column: usize,
    expected: &[&str],
    report: &iqleb_core::ConvertReport,
    requested: &str,
    line: u64,
) {
    assert_eq!(table.types[column], DataType::Utf8);
    let values: Vec<&str> = table.columns[column]
        .iter()
        .map(|v| v.as_deref().expect("no nulls"))
        .collect();
    assert_eq!(values, expected);
    let details: Vec<_> = report
        .note_details
        .iter()
        .filter(|d| d.kind == NoteKind::DeclaredTypeFallback)
        .collect();
    assert_eq!(details.len(), 1, "{:?}", report.note_details);
    assert_eq!(details[0].count, Some(line));
    assert_eq!(details[0].key.as_deref(), Some(requested));
    assert!(
        report.notes.iter().any(|n| n.contains(requested)
            && n.contains(&format!("line {line}"))
            && n.contains("text")),
        "{:?}",
        report.notes
    );
    assert!(report
        .note_details
        .iter()
        .all(|d| d.kind != NoteKind::TypeRecovery));
}

#[test]
fn int64_with_a_zero_padded_value_falls_back_to_whole_column_text() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "z.csv", "id\n12\n007\n3\n");
    let (output, report) = to_parquet(&input, typed(&[("id", ColumnType::Int64)])).unwrap();
    assert_whole_column_text(
        &read_parquet(&output),
        0,
        &["12", "007", "3"],
        &report,
        "Int64",
        3,
    );
}

#[test]
fn int64_with_a_value_beyond_the_range_falls_back_without_rounding() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(
        dir.path(),
        "big.csv",
        "n\n1\n12345678901234567890\n9007199254740993\n",
    );
    let (output, report) = to_parquet(&input, typed(&[("n", ColumnType::Int64)])).unwrap();
    assert_whole_column_text(
        &read_parquet(&output),
        0,
        &["1", "12345678901234567890", "9007199254740993"],
        &report,
        "Int64",
        3,
    );
}

#[test]
fn float64_boolean_date_and_timestamp_fall_back_independently() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(
        dir.path(),
        "m.csv",
        "f,b,d,ts,ok\n1.5,true,2024-01-02,2024-01-02 03:04:05,1\nabc,maybe,2024-13-45,yesterday,2\n",
    );
    let csv = typed(&[
        ("f", ColumnType::Float64),
        ("b", ColumnType::Boolean),
        ("d", ColumnType::Date32),
        ("ts", ColumnType::Timestamp),
        ("ok", ColumnType::Int64),
    ]);
    let (output, report) = to_parquet(&input, csv).unwrap();
    let table = read_parquet(&output);
    for column in 0..4 {
        assert_eq!(table.types[column], DataType::Utf8, "column {column}");
        assert!(table.columns[column].iter().all(Option::is_some));
    }
    assert_eq!(table.types[4], DataType::Int64);
    assert_eq!(
        table.columns[1],
        vec![Some("true".into()), Some("maybe".into())]
    );
    let mut fallbacks: Vec<(String, String, u64)> = report
        .note_details
        .iter()
        .filter(|d| d.kind == NoteKind::DeclaredTypeFallback)
        .map(|d| {
            (
                d.columns[0].clone(),
                d.key.clone().unwrap(),
                d.count.unwrap(),
            )
        })
        .collect();
    fallbacks.sort();
    let expected: Vec<(String, String, u64)> = [
        ("b", "Boolean"),
        ("d", "Date32"),
        ("f", "Float64"),
        ("ts", "Timestamp(us)"),
    ]
    .iter()
    .map(|(c, t)| (c.to_string(), t.to_string(), 3))
    .collect();
    assert_eq!(fallbacks, expected, "{:?}", report.notes);
}

fn late_invalid(rows: usize) -> String {
    let mut text = String::from("keep,late\n");
    for i in 0..rows {
        writeln!(text, "{i},{i}").unwrap();
    }
    writeln!(text, "{rows},0042").unwrap();
    writeln!(text, "{},", rows + 1).unwrap();
    text
}

#[test]
fn an_invalid_value_after_the_sample_keeps_every_row_as_text() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "late.csv", &late_invalid(SAMPLE + 500));
    let (output, report) = to_parquet(&input, typed(&[("late", ColumnType::Int64)])).unwrap();
    let table = read_parquet(&output);
    assert_eq!(report.rows, SAMPLE as u64 + 502);
    assert_eq!(table.types[0], DataType::Int64);
    assert_eq!(table.types[1], DataType::Utf8);
    assert_eq!(table.columns[1].len(), SAMPLE + 502);
    assert_eq!(table.columns[1][SAMPLE + 500].as_deref(), Some("0042"));
    assert_eq!(table.columns[1][SAMPLE + 501], None);
    assert_eq!(table.columns[1].iter().flatten().count(), SAMPLE + 501);
    assert_eq!(table.columns[1][0].as_deref(), Some("0"));
    assert_eq!(
        report
            .note_details
            .iter()
            .find(|d| d.kind == NoteKind::DeclaredTypeFallback)
            .and_then(|d| d.count),
        Some(SAMPLE as u64 + 502)
    );
}

#[test]
fn an_invalid_value_in_a_parallel_chunk_keeps_every_row_as_text() {
    let _guard = ENVIRONMENT.lock().unwrap_or_else(|e| e.into_inner());
    std::env::set_var("IQLEB_TEXT_PARALLEL_MIN_BYTES", "1");
    std::env::set_var("IQLEB_TEXT_PARALLEL_CHUNK_BYTES", "4096");
    std::env::set_var("IQLEB_TEXT_PARALLEL_JOBS", "4");
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "late.csv", &late_invalid(3_000));
    let (output, report) = to_parquet(&input, typed(&[("late", ColumnType::Int64)])).unwrap();
    let table = read_parquet(&output);
    assert_eq!(report.rows, 3_002);
    assert_eq!(table.types[1], DataType::Utf8);
    assert_eq!(table.columns[1][3_000].as_deref(), Some("0042"));
    assert_eq!(table.columns[1][1_234].as_deref(), Some("1234"));
}

#[test]
fn an_unknown_column_is_refused_by_name_and_the_destination_survives() {
    let dir = tempfile::tempdir().unwrap();
    let input = id_file(dir.path());
    let output = input.with_extension("parquet");
    std::fs::write(&output, b"previous").unwrap();
    let options = ConvertOptions {
        csv: typed(&[("qty", ColumnType::Int64), ("nope", ColumnType::Text)]),
        ..Default::default()
    };
    let error = convert(&input, &output, &options, |_| {}).unwrap_err();
    assert!(error.to_string().contains("nope"), "{error}");
    assert_eq!(std::fs::read(&output).unwrap(), b"previous");
    let leftovers: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(leftovers.len(), 2, "{leftovers:?}");
}

#[test]
fn a_column_declared_twice_is_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let input = id_file(dir.path());
    let error = to_parquet(
        &input,
        typed(&[("qty", ColumnType::Int64), ("qty", ColumnType::Text)]),
    )
    .expect_err("refused");
    assert!(error.to_string().contains("qty"), "{error}");
    assert!(!input.with_extension("parquet").exists());
}

#[test]
fn a_failed_conversion_keeps_an_existing_destination() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "bad.csv", "a,b\n1,2\n3\n");
    let output = input.with_extension("parquet");
    std::fs::write(&output, b"previous").unwrap();
    let options = ConvertOptions {
        csv: typed(&[("a", ColumnType::Text)]),
        ..Default::default()
    };
    assert!(convert(&input, &output, &options, |_| {}).is_err());
    assert_eq!(std::fs::read(&output).unwrap(), b"previous");
}

#[test]
fn declaring_the_inferred_types_changes_no_output_byte() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(
        dir.path(),
        "same.csv",
        "i,f,b,d,t\n1,1.5,true,2024-01-02,x\n2,2.5,false,2024-01-03,y\n",
    );
    let (plain, _) = to_parquet(&input, CsvOptions::default()).unwrap();
    let baseline = std::fs::read(&plain).unwrap();
    let csv = typed(&[
        ("i", ColumnType::Int64),
        ("f", ColumnType::Float64),
        ("b", ColumnType::Boolean),
        ("d", ColumnType::Date32),
        ("t", ColumnType::Text),
    ]);
    let (declared, _) = to_parquet(&input, csv).unwrap();
    assert_eq!(std::fs::read(declared).unwrap(), baseline);
}

#[test]
fn inspection_shares_the_declared_types_and_the_fallback_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "z.csv", "id,qty\n007,1\n8,2\n");
    let csv = typed(&[("id", ColumnType::Int64), ("qty", ColumnType::Text)]);
    let info = inspect_with(&input, None, &csv).unwrap();
    assert_eq!(info.columns[0].ui_type, UiType::String);
    assert_eq!(info.columns[1].ui_type, UiType::String);
    let fallback: Vec<_> = info
        .note_details
        .iter()
        .filter(|d| d.kind == NoteKind::DeclaredTypeFallback)
        .collect();
    assert_eq!(fallback.len(), 1);
    assert_eq!(fallback[0].columns, vec!["id".to_string()]);
    assert_eq!(fallback[0].count, Some(2));
    let unknown = inspect_with(&input, None, &typed(&[("nope", ColumnType::Text)]));
    assert!(unknown.unwrap_err().to_string().contains("nope"));
}

#[test]
fn the_reported_line_is_the_one_holding_the_value_even_when_the_value_names_a_line() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "named.csv", "n\n1\nfoo at line 9\n3\n");
    let (output, report) = to_parquet(&input, typed(&[("n", ColumnType::Int64)])).unwrap();
    assert_whole_column_text(
        &read_parquet(&output),
        0,
        &["1", "foo at line 9", "3"],
        &report,
        "Int64",
        3,
    );
}

#[test]
fn an_undeclared_column_keeps_its_own_recovery_note_beside_the_declared_one() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::from("late,id\n");
    for i in 0..SAMPLE {
        writeln!(text, "{i},{i}").unwrap();
    }
    writeln!(text, "not-a-number,007").unwrap();
    let input = write(dir.path(), "both.csv", &text);
    let (output, report) = to_parquet(&input, typed(&[("id", ColumnType::Int64)])).unwrap();
    let table = read_parquet(&output);
    assert_eq!(table.types, vec![DataType::Utf8, DataType::Utf8]);
    let recovery: Vec<_> = report
        .note_details
        .iter()
        .filter(|d| d.kind == NoteKind::TypeRecovery)
        .collect();
    assert_eq!(recovery.len(), 1, "{:?}", report.note_details);
    assert_eq!(recovery[0].columns, vec!["late".to_string()]);
    let declared: Vec<_> = report
        .note_details
        .iter()
        .filter(|d| d.kind == NoteKind::DeclaredTypeFallback)
        .collect();
    assert_eq!(declared.len(), 1, "{:?}", report.note_details);
    assert_eq!(declared[0].columns, vec!["id".to_string()]);
}
