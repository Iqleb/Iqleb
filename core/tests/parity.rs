use arrow::datatypes::SchemaRef;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use std::fs::File;
use std::path::{Path, PathBuf};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn parquet_schema_and_rows(path: &Path) -> (SchemaRef, i64) {
    let file = File::open(path).unwrap_or_else(|e| panic!("open {}: {e}", path.display()));
    let builder = ParquetRecordBatchReaderBuilder::try_new(file).expect("valid parquet");
    let rows = builder.metadata().file_metadata().num_rows();
    (builder.schema().clone(), rows)
}

#[test]
fn csv_conversion_matches_duckdb_ground_truth() {
    let dir = tempfile::tempdir().unwrap();
    let ours = dir.path().join("people.parquet");
    iqleb_core::convert(
        &fixtures().join("people.csv"),
        &ours,
        &iqleb_core::ConvertOptions::default(),
        |_| {},
    )
    .expect("fixture conversion succeeds");

    let (our_schema, our_rows) = parquet_schema_and_rows(&ours);
    let (truth_schema, truth_rows) = parquet_schema_and_rows(&fixtures().join("people.parquet"));

    assert_eq!(our_rows, truth_rows, "row count parity");
    assert_eq!(
        our_schema.fields().len(),
        truth_schema.fields().len(),
        "column count parity"
    );
    for (ours_field, truth_field) in our_schema.fields().iter().zip(truth_schema.fields()) {
        assert_eq!(ours_field.name(), truth_field.name(), "column name parity");
        let ours_ui = iqleb_core::UiType::from_arrow(ours_field.data_type())
            .unwrap_or_else(|| panic!("non-taxonomy type {}", ours_field.data_type()));
        let truth_ui = iqleb_core::UiType::from_arrow(truth_field.data_type())
            .unwrap_or_else(|| panic!("ground truth type {}", truth_field.data_type()));
        assert_eq!(
            ours_ui,
            truth_ui,
            "type parity for column '{}'",
            ours_field.name()
        );
    }
}

#[test]
fn json_and_jsonl_fixtures_agree_with_each_other() {
    let dir = tempfile::tempdir().unwrap();
    let from_json = dir.path().join("j.parquet");
    let from_jsonl = dir.path().join("jl.parquet");
    for (input, output) in [
        (fixtures().join("people.json"), &from_json),
        (fixtures().join("people.jsonl"), &from_jsonl),
    ] {
        iqleb_core::convert(
            &input,
            output,
            &iqleb_core::ConvertOptions::default(),
            |_| {},
        )
        .expect("fixture conversion succeeds");
    }
    let (json_schema, json_rows) = parquet_schema_and_rows(&from_json);
    let (jsonl_schema, jsonl_rows) = parquet_schema_and_rows(&from_jsonl);
    assert_eq!(json_rows, 10);
    assert_eq!(jsonl_rows, 10);
    assert_eq!(json_schema, jsonl_schema);
}
