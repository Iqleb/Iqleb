use crate::common::ipc_file::ipc_file;
use crate::common::options::options_for;
use crate::common::write_file;
use arrow::array::{ArrayRef, RecordBatch, StringArray};
use iqleb_core::{convert, verify_output, CsvOptions, OutputFormat};
use std::path::Path;
use std::sync::Arc;

fn run(input: &Path, to: OutputFormat) -> u64 {
    convert(
        input,
        &input.with_extension(to.extension()),
        &options_for(to),
        |_| {},
    )
    .unwrap()
    .rows
}

fn round_trip(dir: &Path, input: &Path) -> String {
    let rows = run(input, OutputFormat::Xlsx);
    let xlsx = input.with_extension("xlsx");
    verify_output(
        input,
        &xlsx,
        OutputFormat::Xlsx,
        rows,
        None,
        &CsvOptions::default(),
        &Default::default(),
    )
    .unwrap();
    let back = xlsx.with_file_name("back.xlsx");
    std::fs::rename(&xlsx, &back).unwrap();
    let jsonl_rows = run(&back, OutputFormat::Jsonl);
    assert_eq!(jsonl_rows, rows);
    std::fs::read_to_string(dir.join("back.jsonl")).unwrap()
}

#[test]
fn a_single_empty_column_name_round_trips_through_xlsx() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "k.jsonl",
        "{\"\":\"v1\"}\n{\"\":\"v2\"}\n{\"\":\"v3\"}\n",
    );
    assert_eq!(
        round_trip(dir.path(), &input),
        "{\"column_1\":\"v1\"}\n{\"column_1\":\"v2\"}\n{\"column_1\":\"v3\"}\n"
    );
}

#[test]
fn a_single_empty_column_name_from_arrow_round_trips_through_xlsx() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("k.arrow");
    let values: ArrayRef = Arc::new(StringArray::from(vec!["v1", "v2", "v3"]));
    let batch = RecordBatch::try_from_iter([("", values)]).unwrap();
    std::fs::write(&input, ipc_file(&batch)).unwrap();
    assert_eq!(
        round_trip(dir.path(), &input),
        "{\"column_1\":\"v1\"}\n{\"column_1\":\"v2\"}\n{\"column_1\":\"v3\"}\n"
    );
}

#[test]
fn a_single_empty_column_name_with_an_empty_first_value_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "k.jsonl", "{\"\":\"\"}\n{\"\":\"v2\"}\n");
    assert_eq!(
        round_trip(dir.path(), &input),
        "{\"column_1\":null}\n{\"column_1\":\"v2\"}\n"
    );
}

#[test]
fn a_whitespace_only_column_name_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "k.jsonl", "{\" \":\"v1\"}\n{\" \":\"v2\"}\n");
    assert_eq!(
        round_trip(dir.path(), &input),
        "{\"column_1\":\"v1\"}\n{\"column_1\":\"v2\"}\n"
    );
}

#[test]
fn an_empty_name_beside_other_columns_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "k.jsonl",
        "{\"\":\"a\",\"b\":\"x\"}\n{\"\":\"c\",\"b\":\"y\"}\n",
    );
    assert_eq!(
        round_trip(dir.path(), &input),
        "{\"column_1\":\"a\",\"b\":\"x\"}\n{\"column_1\":\"c\",\"b\":\"y\"}\n"
    );
}
