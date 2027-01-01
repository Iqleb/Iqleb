use crate::common::options::options_for;
use std::path::{Path, PathBuf};

use iqleb_core::{convert, inspect, OutputFormat};
use serde::Deserialize;

#[derive(Deserialize)]
struct Fixture {
    file: String,
    rows: u64,
    columns: usize,
    writer: String,
}

fn matrix_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/parquet-matrix")
}

fn fixtures() -> Vec<Fixture> {
    let manifest_path = matrix_dir().join("manifest.json");
    let raw = std::fs::read_to_string(&manifest_path).unwrap_or_else(|e| {
        panic!(
            "read {}: {e} — regenerate with scripts/fixtures/gen_parquet.py",
            manifest_path.display()
        )
    });
    serde_json::from_str(&raw).expect("manifest.json parses")
}

fn place_fixture(bytes: &[u8]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::Builder::new()
        .prefix("iqleb-fixture-")
        .tempdir()
        .expect("create temp fixture dir");
    let path = dir.path().join("fixture.parquet");
    std::fs::write(&path, bytes).expect("write fixture bytes");
    (dir, path)
}

#[test]
fn every_fixture_reads_to_the_reference_row_count() {
    let fixtures = fixtures();
    assert!(
        fixtures.len() >= 10,
        "the fixture matrix shrank to {} — regenerate with \
         scripts/fixtures/gen_parquet.py",
        fixtures.len()
    );
    let mut writers: Vec<&str> = fixtures.iter().map(|f| f.writer.as_str()).collect();
    writers.sort_unstable();
    writers.dedup();
    assert!(
        writers.len() >= 2,
        "only {writers:?} of the expected writers are represented — the matrix \
         lost a writer, regenerate"
    );

    for fx in &fixtures {
        let path = matrix_dir().join(&fx.file);
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        let (_dir, temp) = place_fixture(&bytes);

        let info = inspect(&temp, None).unwrap_or_else(|e| {
            panic!(
                "{} ({}): a genuine writer's file was rejected: {e}",
                fx.file, fx.writer
            )
        });
        assert_eq!(
            info.columns.len(),
            fx.columns,
            "{} ({}): column count differs from the pyarrow oracle ({} vs {})",
            fx.file,
            fx.writer,
            info.columns.len(),
            fx.columns
        );

        let out = temp.with_extension("out.csv");
        let options = options_for(OutputFormat::Csv);
        let report = convert(&temp, &out, &options, |_| {}).unwrap_or_else(|e| {
            panic!(
                "{} ({}): convert failed on a genuine writer's file: {e}",
                fx.file, fx.writer
            )
        });
        assert_eq!(
            report.rows, fx.rows,
            "{} ({}): row count differs from the pyarrow oracle ({} vs {})",
            fx.file, fx.writer, report.rows, fx.rows
        );
    }
}

#[test]
fn dictionaries_with_more_entries_than_their_chunk_has_values_read() {
    for (file, rows) in [
        ("pyarrow_unused_categories.parquet", 2),
        ("pyarrow_small_last_row_group.parquet", 1002),
        ("pandas_categorical.parquet", 2),
        ("duckdb_enum.parquet", 3),
        ("polars_enum.parquet", 2),
        ("fastparquet_categorical.parquet", 2),
    ] {
        let path = matrix_dir().join(file);
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        let (_dir, temp) = place_fixture(&bytes);

        let info = inspect(&temp, None).unwrap_or_else(|e| panic!("{file}: inspect failed: {e}"));
        assert_eq!(info.row_count, Some(rows), "{file}: inspect row count");

        let out = temp.with_extension("out.csv");
        let options = options_for(OutputFormat::Csv);
        let report = convert(&temp, &out, &options, |_| {})
            .unwrap_or_else(|e| panic!("{file}: convert failed: {e}"));
        assert_eq!(report.rows, rows, "{file}: converted row count");
    }
}
