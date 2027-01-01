use std::fs;
use std::path::Path;

use arrow::array::{Array, Int64Array, StringArray};
use iqleb_core::{
    convert_with_resources, ConvertOptions, ConvertReport, IqlebError, ResourceArbiter,
};
use parquet::arrow::arrow_reader::{ParquetRecordBatchReader, ParquetRecordBatchReaderBuilder};
use rusqlite::Connection;

fn to_parquet(
    input: &Path,
    output: &Path,
    resources: &ResourceArbiter,
) -> Result<ConvertReport, IqlebError> {
    convert_with_resources(input, output, &ConvertOptions::default(), resources, |_| {})
}

fn rows_of(output: &Path) -> ParquetRecordBatchReader {
    ParquetRecordBatchReaderBuilder::try_new(fs::File::open(output).unwrap())
        .unwrap()
        .build()
        .unwrap()
}

fn header(columns: usize) -> String {
    (0..columns)
        .map(|col| format!("c{col}"))
        .collect::<Vec<_>>()
        .join(",")
}

#[test]
fn wide_sqlite_parquet_preserves_values_inline_and_parallel() {
    let dir = tempfile::tempdir().unwrap();
    for (width, expected_rows) in [(320, 128), (2000, 600)] {
        let input = dir.path().join(format!("wide-{width}.sqlite"));
        let connection = Connection::open(&input).unwrap();
        let fields = (0..width)
            .map(|i| format!("c{i} INTEGER"))
            .collect::<Vec<_>>()
            .join(",");
        connection
            .execute_batch(&format!("CREATE TABLE t ({fields})"))
            .unwrap();
        for row in 0..expected_rows {
            let values = (0..width)
                .map(|col| {
                    if row == 0 {
                        "NULL".to_owned()
                    } else {
                        (row * width + col).to_string()
                    }
                })
                .collect::<Vec<_>>()
                .join(",");
            connection
                .execute_batch(&format!("INSERT INTO t VALUES ({values})"))
                .unwrap();
        }
        drop(connection);
        for cpu in [1, 8] {
            let output = dir.path().join(format!("wide-{width}-{cpu}.parquet"));
            let resources = ResourceArbiter::new(cpu, 2048 * 1024 * 1024);
            let report = to_parquet(&input, &output, &resources).unwrap();
            assert_eq!(report.rows, expected_rows as u64);
            let reader = rows_of(&output);
            let mut row = 0;
            for batch in reader {
                let batch = batch.unwrap();
                assert_eq!(batch.num_columns(), width);
                for index in 0..batch.num_rows() {
                    for col in 0..width {
                        let array = batch
                            .column(col)
                            .as_any()
                            .downcast_ref::<Int64Array>()
                            .unwrap();
                        if row == 0 {
                            assert!(array.is_null(index));
                        } else {
                            assert_eq!(array.value(index), (row * width + col) as i64);
                        }
                    }
                    row += 1;
                }
            }
            assert_eq!(row, expected_rows);
            assert_eq!(resources.usage().memory_bytes, 0);
        }
    }
}

#[test]
fn wide_json_parquet_preserves_every_column() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("wide.json");
    let values = (0..2049)
        .map(|col| {
            (
                format!("c{col:04}"),
                if col % 2 == 0 {
                    serde_json::json!(col)
                } else {
                    serde_json::json!(format!("value-{col}"))
                },
            )
        })
        .collect::<serde_json::Map<_, _>>();
    fs::write(&input, serde_json::to_vec(&vec![values]).unwrap()).unwrap();
    let output = dir.path().join("wide.parquet");
    let resources = ResourceArbiter::new(1, 640 * 1024 * 1024);
    let report = to_parquet(&input, &output, &resources).unwrap();
    assert_eq!(report.rows, 1);
    let mut reader = rows_of(&output);
    let batch = reader.next().unwrap().unwrap();
    assert_eq!(batch.num_columns(), 2049);
    for col in 0..2049 {
        if col % 2 == 0 {
            assert_eq!(
                batch
                    .column(col)
                    .as_any()
                    .downcast_ref::<Int64Array>()
                    .unwrap()
                    .value(0),
                col as i64
            );
        } else {
            assert_eq!(
                batch
                    .column(col)
                    .as_any()
                    .downcast_ref::<StringArray>()
                    .unwrap()
                    .value(0),
                format!("value-{col}")
            );
        }
    }
    assert!(reader.next().is_none());
}

#[test]
fn impossible_parquet_schema_preserves_destination_and_releases_resources() {
    use arrow::array::{ArrayRef, RecordBatch};
    use arrow::datatypes::{DataType, Field, Schema};
    use arrow::ipc::writer::FileWriter;
    use std::sync::Arc;

    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("wide.arrow");
    let schema = Arc::new(Schema::new(
        (0..60_000)
            .map(|col| Field::new(format!("c{col}"), DataType::Int64, false))
            .collect::<Vec<_>>(),
    ));
    let columns = (0..60_000)
        .map(|col| Arc::new(Int64Array::from(vec![col as i64])) as ArrayRef)
        .collect();
    let batch = RecordBatch::try_new(schema.clone(), columns).unwrap();
    let mut writer = FileWriter::try_new(fs::File::create(&input).unwrap(), &schema).unwrap();
    writer.write(&batch).unwrap();
    writer.finish().unwrap();
    drop(writer);
    for cpu in [1, 8] {
        let output = dir.path().join("existing.parquet");
        fs::write(&output, b"keep this destination").unwrap();
        let resources = ResourceArbiter::new(cpu, 2048 * 1024 * 1024);
        let error = to_parquet(&input, &output, &resources).unwrap_err();
        assert!(matches!(error, IqlebError::NeedsMemory { .. }));
        assert!(
            error
                .to_string()
                .ends_with("Parquet schema encoders requires 325 MiB; limit is 320 MiB"),
            "{error}"
        );
        assert_eq!(fs::read(&output).unwrap(), b"keep this destination");
        assert_eq!(resources.usage().memory_bytes, 0);
        assert_eq!(resources.usage().cpu_slots, 0);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }
}

#[test]
fn a_schema_too_wide_for_a_small_budget_is_refused_and_converts_with_more() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("wide.csv");
    let header = header(20_000);
    let row = (0..20_000)
        .map(|col| col.to_string())
        .collect::<Vec<_>>()
        .join(",");
    fs::write(&input, format!("{header}\n{row}\n")).unwrap();
    let output = dir.path().join("wide.parquet");
    fs::write(&output, b"keep this destination").unwrap();
    let small = ResourceArbiter::new(1, 256 * 1024 * 1024);
    let error = to_parquet(&input, &output, &small).unwrap_err();
    assert_eq!(error.kind(), "needs-memory");
    assert!(
        error.to_string().ends_with(
            "Parquet schema encoders requires 106 MiB; limit is 80 MiB. Close other apps and try again, or set IQLEB_MEMORY_BUDGET_MB to 640 or more to raise the limit."
        ),
        "{error}"
    );
    assert_eq!(fs::read(&output).unwrap(), b"keep this destination");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    assert_eq!(
        (small.usage().cpu_slots, small.usage().memory_bytes),
        (0, 0)
    );
    let report = to_parquet(&input, &output, &ResourceArbiter::new(1, 640 * 1024 * 1024)).unwrap();
    assert_eq!(report.rows, 1);
}

fn write_ones_csv(path: &Path, columns: usize, rows: usize) {
    use std::io::Write;
    let mut out = std::io::BufWriter::new(fs::File::create(path).unwrap());
    let header = header(columns);
    writeln!(out, "{header}").unwrap();
    let row = vec!["1"; columns].join(",");
    for _ in 0..rows {
        writeln!(out, "{row}").unwrap();
    }
    out.flush().unwrap();
}

fn convert_ones_csv_to_parquet(columns: usize, rows: usize) {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(format!("w{columns}x{rows}.csv"));
    write_ones_csv(&input, columns, rows);
    let output = dir.path().join("out.parquet");
    let resources = ResourceArbiter::new(2, 2048 * 1024 * 1024);
    let report = to_parquet(&input, &output, &resources)
        .unwrap_or_else(|error| panic!("{columns}x{rows}: {error}"));
    assert_eq!(report.rows, rows as u64);
    let metadata = ParquetRecordBatchReaderBuilder::try_new(fs::File::open(output).unwrap())
        .unwrap()
        .metadata()
        .clone();
    assert_eq!(metadata.file_metadata().num_rows(), rows as i64);
    assert_eq!(
        metadata.file_metadata().schema_descr().num_columns(),
        columns
    );
    assert_eq!(resources.usage().memory_bytes, 0);
}

#[test]
fn a_wide_csv_under_the_parallel_threshold_converts_to_parquet() {
    convert_ones_csv_to_parquet(2000, 2000);
}

#[test]
#[ignore = "large: writes a 47 MB CSV; run manually"]
fn five_hundred_columns_by_forty_seven_thousand_rows_convert_to_parquet() {
    convert_ones_csv_to_parquet(500, 47_000);
}

#[test]
#[ignore = "large: writes a 280 MB CSV; run manually"]
fn one_hundred_columns_by_one_point_four_million_rows_convert_to_parquet() {
    convert_ones_csv_to_parquet(100, 1_400_000);
}

#[test]
fn every_admitted_width_converts_or_is_refused_naming_its_columns() {
    let dir = tempfile::tempdir().unwrap();
    for width in [4046usize, 4047, 4096] {
        let input = dir.path().join(format!("w{width}x1.csv"));
        write_ones_csv(&input, width, 1);
        let output = dir.path().join(format!("w{width}.parquet"));
        let resources = ResourceArbiter::new(1, 2048 * 1024 * 1024);
        match to_parquet(&input, &output, &resources) {
            Ok(report) => assert_eq!(report.rows, 1),
            Err(error) => {
                assert_eq!(error.kind(), "needs-memory", "{width}: {error}");
                assert!(
                    error.to_string().contains(&format!("{width} columns")),
                    "{error}"
                );
                assert!(!output.exists(), "{width}: {error}");
            }
        }
    }
}

#[test]
fn wide_csv_with_5000_columns_converts_to_parquet_with_the_default_budget() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("wide5000.csv");
    let header = header(5000);
    let rows = (0..2)
        .map(|row| {
            (0..5000)
                .map(|col| (row * col).to_string())
                .collect::<Vec<_>>()
                .join(",")
        })
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(&input, format!("{header}\n{rows}\n")).unwrap();
    let output = dir.path().join("wide5000.parquet");
    let resources = ResourceArbiter::new(1, 640 * 1024 * 1024);
    let report = to_parquet(&input, &output, &resources).unwrap();
    assert_eq!(report.rows, 2);
    let mut reader = rows_of(&output);
    let batch = reader.next().unwrap().unwrap();
    assert_eq!(batch.num_columns(), 5000);
    for col in [0usize, 1, 4999] {
        let values = batch
            .column(col)
            .as_any()
            .downcast_ref::<Int64Array>()
            .unwrap();
        assert_eq!(values.value(0), 0);
        assert_eq!(values.value(1), col as i64);
    }
}
