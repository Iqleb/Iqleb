use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::*;

const ORDERS: &str = "id,qty,when\n001,3,2024-01-05\n002,4,2024-01-06\n";

fn input(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, ORDERS).unwrap();
    path
}

fn request(
    input: &Path,
    to: OutputFormat,
    all_strings: bool,
    types: Value,
) -> Result<ConvertOptions, AppError> {
    let extras: ConvertExtras = serde_json::from_value(json!({ "columnTypes": types })).unwrap();
    let mut options = ConvertOptions {
        to,
        ..Default::default()
    };
    options.csv.all_strings = all_strings;
    extras.apply_for(input, options)
}

fn arrow_types(path: &Path) -> Vec<String> {
    iqleb_core::inspect(path, None)
        .unwrap()
        .columns
        .into_iter()
        .map(|column| column.arrow_type)
        .collect()
}

#[test]
fn a_declared_type_is_the_type_written_to_parquet() {
    let dir = tempfile::tempdir().unwrap();
    let source = input(dir.path(), "orders.csv");
    let output = dir.path().join("orders.parquet");
    let options = request(
        &source,
        OutputFormat::Parquet,
        false,
        json!([
            { "name": "id", "readAs": "text" },
            { "name": "qty", "readAs": "float64" },
            { "name": "when", "readAs": "timestamp" },
        ]),
    )
    .unwrap();
    let report = iqleb_core::convert(&source, &output, &options, |_| {}).unwrap();
    assert_eq!(report.note_details, []);
    assert_eq!(arrow_types(&output), ["Utf8", "Float64", "Timestamp(µs)"]);
}

#[test]
fn a_misfit_anywhere_in_the_file_is_reported_by_the_conversion() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("orders.csv");
    std::fs::write(&source, format!("{ORDERS}003,five,2024-01-07\n")).unwrap();
    let output = dir.path().join("orders.parquet");
    let options = request(
        &source,
        OutputFormat::Parquet,
        false,
        json!([{ "name": "qty", "readAs": "int64" }]),
    )
    .unwrap();
    let report = iqleb_core::convert(&source, &output, &options, |_| {}).unwrap();
    let detail = serde_json::to_value(&report.note_details).unwrap();
    assert_eq!(
        detail,
        json!([{ "kind": "declaredTypeFallback", "key": "Int64", "columns": ["qty"], "count": 4 }])
    );
    assert_eq!(arrow_types(&output)[1], "Utf8");
}

#[test]
fn a_request_that_cannot_be_honoured_is_refused_before_any_output_exists() {
    let dir = tempfile::tempdir().unwrap();
    let csv = input(dir.path(), "orders.csv");
    let one = json!([{ "name": "id", "readAs": "text" }]);
    let refusals = [
        (input(dir.path(), "orders.parquet"), false, one.clone()),
        (input(dir.path(), "orders.xlsx"), false, one),
        (
            csv.clone(),
            false,
            json!([
                { "name": "id", "readAs": "text" },
                { "name": "id", "readAs": "int64" },
            ]),
        ),
        (
            csv.clone(),
            false,
            json!([{ "name": "", "readAs": "text" }]),
        ),
        (
            csv.clone(),
            true,
            json!([{ "name": "id", "readAs": "int64" }]),
        ),
    ];
    let before = std::fs::read_dir(dir.path()).unwrap().count();
    for (source, all_strings, types) in refusals {
        let refused =
            request(&source, OutputFormat::Parquet, all_strings, types.clone()).unwrap_err();
        assert_eq!(refused.kind, "internal", "{types}");
    }
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), before);
}

#[test]
fn text_entries_are_accepted_while_every_column_is_read_as_text() {
    let dir = tempfile::tempdir().unwrap();
    let source = input(dir.path(), "orders.csv");
    let options = request(
        &source,
        OutputFormat::Parquet,
        true,
        json!([{ "name": "id", "readAs": "text" }]),
    )
    .unwrap();
    assert_eq!(
        options.csv.column_types,
        [("id".to_owned(), ColumnType::Text)]
    );
}

#[test]
fn fixed_width_text_takes_a_list() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["orders.tsv", "orders.psv", "orders.txt", "orders.fwf"] {
        let source = input(dir.path(), name);
        let types = json!([{ "name": "id", "readAs": "text" }]);
        assert!(
            request(&source, OutputFormat::Parquet, false, types).is_ok(),
            "{name}"
        );
    }
}

#[test]
fn another_refusal_gains_no_column() {
    let declared = [("id".to_owned(), ColumnType::Int64)];
    let other = naming_column(internal_error("the value of 'id' is unknown"), &declared);
    assert!(!other.fields.contains_key("column"));
}

#[test]
fn the_refusal_names_the_missing_column_and_not_the_first_one_declared() {
    let dir = tempfile::tempdir().unwrap();
    let source = input(dir.path(), "orders.csv");
    let output = dir.path().join("orders.parquet");
    let options = request(
        &source,
        OutputFormat::Parquet,
        false,
        json!([
            { "name": "id", "readAs": "text" },
            { "name": "total", "readAs": "int64" },
        ]),
    )
    .unwrap();
    let refused = iqleb_core::convert(&source, &output, &options, |_| {}).unwrap_err();
    let refused = naming_column(AppError::from(refused), &options.csv.column_types);
    assert_eq!(refused.kind, "read-failed");
    assert_eq!(refused.fields["column"], "total");
    assert!(!output.exists());
}

#[test]
fn a_failed_read_that_is_not_an_option_refusal_gains_no_column() {
    let declared = [("id".to_owned(), ColumnType::Int64)];
    let failed = AppError {
        kind: "read-failed".to_owned(),
        message: "the value of 'id' is unknown".to_owned(),
        fields: Default::default(),
    };
    let failed = naming_column(failed, &declared);
    assert!(!failed.fields.contains_key("column"));
}

#[test]
fn an_absent_or_empty_list_is_accepted_for_an_input_that_takes_no_list() {
    let csv = CsvOptions::default();
    for list in [None, Some(Vec::new())] {
        let declared = declared_types(list, Path::new("book.xlsx"), &csv).unwrap();
        assert!(declared.is_empty());
    }
}

#[test]
fn the_commands_that_take_several_inputs_keep_refusing_a_list() {
    for (name, source) in [
        ("convert_plan", include_str!("../convert_plan.rs")),
        ("convert_sheets", include_str!("../convert_sheets.rs")),
        ("convert_frames", include_str!("../convert_frames.rs")),
        ("convert_members", include_str!("../convert_members.rs")),
        ("convert_slides", include_str!("../convert_slides.rs")),
        ("convert_combined", include_str!("../convert_combined.rs")),
    ] {
        assert!(source.contains(".apply(ConvertOptions {"), "{name}");
        assert!(!source.contains("apply_for"), "{name}");
    }
}
