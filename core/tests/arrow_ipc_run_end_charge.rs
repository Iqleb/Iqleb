#![cfg(target_os = "linux")]

use crate::common::address_space::cap_address_space;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use arrow::array::{
    ArrayRef, BinaryArray, BooleanArray, Date32Array, Decimal128Array, Float64Array, Int16Array,
    Int32Array, Int64Array, Int8Array, ListArray, PrimitiveArray, RecordBatch, RunArray,
    StringArray, StructArray, TimestampMicrosecondArray,
};
use arrow::buffer::{OffsetBuffer, ScalarBuffer};
use arrow::datatypes::{Field, Int16Type, Int32Type, Int64Type, RunEndIndexType, Schema};
use arrow::ipc::writer::FileWriter;
use iqleb_core::{convert, inspect, ConvertOptions, OutputFormat};

const CHILD_ENV: &str = "IQLEB_RUN_END_CHARGE_CHILD";
const MIB_ROWS: i32 = 1 << 20;
const WORKING_SET_FLOOR_MB: u64 = 128;
const NARROW_ROWS_CHARGE: u64 = 17 * i16::MAX as u64;
const CAPPED_BUDGET_MB: u64 = 256;
const ADDRESS_SPACE_CAP: u64 = 1536 * 1024 * 1024;

fn runs<K: RunEndIndexType>(rows: K::Native, values: ArrayRef) -> ArrayRef {
    let ends = PrimitiveArray::<K>::new(ScalarBuffer::from(vec![rows]), None);
    Arc::new(RunArray::<K>::try_new(&ends, values.as_ref()).unwrap())
}

fn write(dir: &Path, columns: Vec<ArrayRef>) -> PathBuf {
    let fields: Vec<Field> = columns
        .iter()
        .enumerate()
        .map(|(index, column)| Field::new(format!("c{index}"), column.data_type().clone(), false))
        .collect();
    let schema = Arc::new(Schema::new(fields));
    let batch = RecordBatch::try_new(schema.clone(), columns).unwrap();
    let path = dir.join("runs.arrow");
    let mut writer = FileWriter::try_new(std::fs::File::create(&path).unwrap(), &schema).unwrap();
    writer.write(&batch).unwrap();
    writer.finish().unwrap();
    path
}

fn options() -> ConvertOptions {
    ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    }
}

fn convert_kind(input: &Path) -> Result<(), String> {
    let output = input.with_extension("csv");
    let result = convert(input, &output, &options(), |_| {});
    let _ = std::fs::remove_file(&output);
    result.map(|_| ()).map_err(|e| e.kind().to_string())
}

fn inspect_kind(input: &Path) -> Result<(), String> {
    inspect(input, None)
        .map(|_| ())
        .map_err(|e| e.kind().to_string())
}

fn in_child() -> bool {
    std::env::var(CHILD_ENV).is_ok()
}

fn spawn_child(budget_mb: u64) {
    let name = std::thread::current().name().unwrap().to_string();
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &name, "--include-ignored", "--nocapture"])
        .env(CHILD_ENV, "1")
        .env("IQLEB_MEMORY_BUDGET_MB", budget_mb.to_string())
        .output()
        .unwrap();
    assert!(
        crate::common::passed_one_test(&output),
        "child with a {budget_mb} MiB budget did not finish cleanly ({:?}):\n{}{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn at_the_boundary(per_row_bytes: u64, column: impl Fn(i32) -> Vec<ArrayRef>) {
    let mebibytes = WORKING_SET_FLOOR_MB.div_ceil(per_row_bytes);
    let rows = i32::try_from(mebibytes).unwrap() * MIB_ROWS;
    if !in_child() {
        return spawn_child(per_row_bytes * mebibytes);
    }
    let dir = tempfile::tempdir().unwrap();
    let at_limit = write(dir.path(), column(rows));
    assert_eq!(inspect_kind(&at_limit), Ok(()));
    assert_eq!(convert_kind(&at_limit), Ok(()));
    let over = write(dir.path(), column(rows + 1));
    assert_eq!(inspect_kind(&over), Err("needs-memory".to_string()));
    assert_eq!(convert_kind(&over), Err("needs-memory".to_string()));
}

#[test]
fn an_int8_column_converts_at_the_limit_and_is_refused_one_row_over() {
    at_the_boundary(17, |rows| {
        vec![runs::<Int32Type>(rows, Arc::new(Int8Array::from(vec![7])))]
    });
}

#[test]
fn an_int64_column_converts_at_the_limit_and_is_refused_one_row_over() {
    at_the_boundary(24, |rows| {
        vec![runs::<Int32Type>(rows, Arc::new(Int64Array::from(vec![7])))]
    });
}

#[test]
fn a_float_column_converts_at_the_limit_and_is_refused_one_row_over() {
    at_the_boundary(24, |rows| {
        vec![runs::<Int32Type>(
            rows,
            Arc::new(Float64Array::from(vec![0.5])),
        )]
    });
}

#[test]
fn a_boolean_column_converts_at_the_limit_and_is_refused_one_row_over() {
    at_the_boundary(10, |rows| {
        vec![runs::<Int32Type>(
            rows,
            Arc::new(BooleanArray::from(vec![true])),
        )]
    });
}

#[test]
fn a_date_column_converts_at_the_limit_and_is_refused_one_row_over() {
    at_the_boundary(16, |rows| {
        vec![runs::<Int32Type>(
            rows,
            Arc::new(Date32Array::from(vec![1])),
        )]
    });
}

#[test]
fn a_timestamp_column_converts_at_the_limit_and_is_refused_one_row_over() {
    at_the_boundary(24, |rows| {
        vec![runs::<Int32Type>(
            rows,
            Arc::new(TimestampMicrosecondArray::from(vec![1])),
        )]
    });
}

#[test]
fn a_text_column_converts_at_the_limit_and_is_refused_one_row_over() {
    at_the_boundary(13, |rows| {
        vec![runs::<Int32Type>(
            rows,
            Arc::new(StringArray::from(vec!["x"])),
        )]
    });
}

#[test]
fn a_binary_column_converts_at_the_limit_and_is_refused_one_row_over() {
    at_the_boundary(13, |rows| {
        vec![runs::<Int32Type>(
            rows,
            Arc::new(BinaryArray::from(vec![&b"x"[..]])),
        )]
    });
}

#[test]
fn a_decimal_column_converts_at_the_limit_and_is_refused_one_row_over() {
    at_the_boundary(68, |rows| {
        let values = Decimal128Array::from(vec![150_i128])
            .with_precision_and_scale(10, 2)
            .unwrap();
        vec![runs::<Int32Type>(rows, Arc::new(values))]
    });
}

#[test]
fn a_run_end_column_inside_a_struct_converts_at_the_limit_and_is_refused_one_row_over() {
    at_the_boundary(17, |rows| {
        let inner = runs::<Int32Type>(rows, Arc::new(Int8Array::from(vec![7])));
        let field = Field::new("r", inner.data_type().clone(), false);
        vec![Arc::new(StructArray::new(
            vec![field].into(),
            vec![inner],
            None,
        ))]
    });
}

#[test]
fn a_run_end_column_inside_a_list_converts_at_the_limit_and_is_refused_one_row_over() {
    at_the_boundary(17, |rows| {
        let inner = runs::<Int32Type>(rows, Arc::new(Int8Array::from(vec![7])));
        let field = Arc::new(Field::new("item", inner.data_type().clone(), false));
        let offsets: Vec<i32> = (0..rows).step_by(1024).chain([rows]).collect();
        vec![Arc::new(ListArray::new(
            field,
            OffsetBuffer::new(ScalarBuffer::from(offsets)),
            inner,
            None,
        ))]
    });
}

#[test]
fn two_columns_share_one_budget() {
    at_the_boundary(34, |rows| {
        vec![
            runs::<Int32Type>(rows, Arc::new(Int8Array::from(vec![7]))),
            runs::<Int32Type>(rows, Arc::new(Int8Array::from(vec![8]))),
        ]
    });
}

fn narrow_run_ends(columns: u64) -> Vec<ArrayRef> {
    (0..columns)
        .map(|_| runs::<Int16Type>(i16::MAX, Arc::new(Int8Array::from(vec![7]))))
        .collect()
}

#[test]
fn narrow_run_ends_are_charged_across_columns() {
    let fitting = WORKING_SET_FLOOR_MB * 1024 * 1024 / NARROW_ROWS_CHARGE;
    if !in_child() {
        return spawn_child(WORKING_SET_FLOOR_MB);
    }
    let dir = tempfile::tempdir().unwrap();
    let at_limit = write(dir.path(), narrow_run_ends(fitting));
    assert_eq!(convert_kind(&at_limit), Ok(()));
    let over = write(dir.path(), narrow_run_ends(fitting + 1));
    assert_eq!(convert_kind(&over), Err("needs-memory".to_string()));
}

#[test]
fn wide_run_ends_are_charged_like_medium_ones() {
    at_the_boundary(17, |rows| {
        vec![runs::<Int64Type>(
            i64::from(rows),
            Arc::new(Int8Array::from(vec![7])),
        )]
    });
}

#[test]
fn a_long_value_is_charged_for_every_repeat() {
    if !in_child() {
        return spawn_child(CAPPED_BUDGET_MB);
    }
    let dir = tempfile::tempdir().unwrap();
    let value = "v".repeat(4096);
    let column =
        |rows: i32| runs::<Int32Type>(rows, Arc::new(StringArray::from(vec![value.as_str()])));
    assert_eq!(
        convert_kind(&write(dir.path(), vec![column(10_000)])),
        Ok(())
    );
    assert_eq!(
        convert_kind(&write(dir.path(), vec![column(100_000)])),
        Err("needs-memory".to_string())
    );
}

#[test]
fn a_file_the_old_estimate_admitted_is_refused_before_it_can_exceed_the_address_space() {
    if !in_child() {
        return spawn_child(CAPPED_BUDGET_MB);
    }
    let dir = tempfile::tempdir().unwrap();
    let narrow = write(
        dir.path(),
        vec![runs::<Int32Type>(
            150_000_000,
            Arc::new(Int8Array::from(vec![7])),
        )],
    );
    cap_address_space(ADDRESS_SPACE_CAP);
    assert_eq!(convert_kind(&narrow), Err("needs-memory".to_string()));
    assert_eq!(inspect_kind(&narrow), Err("needs-memory".to_string()));
    let wide = write(
        dir.path(),
        vec![runs::<Int32Type>(
            60_000_000,
            Arc::new(Int32Array::from(vec![7])),
        )],
    );
    assert_eq!(convert_kind(&wide), Err("needs-memory".to_string()));
    let short = write(
        dir.path(),
        vec![runs::<Int32Type>(1000, Arc::new(Int16Array::from(vec![7])))],
    );
    assert_eq!(convert_kind(&short), Ok(()));
}

const DECLARED_ROWS: i32 = 1000;

fn declared_longer(input: &Path, rows: i64) {
    let mut bytes = std::fs::read(input).unwrap();
    let from = i64::from(DECLARED_ROWS).to_le_bytes();
    let to = rows.to_le_bytes();
    let mut patched = 0;
    let mut at = 0;
    while at + 8 <= bytes.len() {
        if bytes[at..at + 8] == from {
            bytes[at..at + 8].copy_from_slice(&to);
            patched += 1;
            at += 8;
        } else {
            at += 1;
        }
    }
    assert!(patched >= 2);
    std::fs::write(input, bytes).unwrap();
}

fn three_runs() -> ArrayRef {
    let ends = Int32Array::from(vec![600, 900, DECLARED_ROWS]);
    Arc::new(RunArray::<Int32Type>::try_new(&ends, &Int8Array::from(vec![1, 2, 3])).unwrap())
}

#[test]
fn a_declared_length_is_refused_as_memory_before_the_batch_is_decoded() {
    if !in_child() {
        return spawn_child(WORKING_SET_FLOOR_MB);
    }
    let dir = tempfile::tempdir().unwrap();
    let flat = write(dir.path(), vec![three_runs()]);
    declared_longer(&flat, 100_000_000);
    assert_eq!(convert_kind(&flat), Err("needs-memory".to_string()));
    assert_eq!(inspect_kind(&flat), Err("needs-memory".to_string()));
    let inner = three_runs();
    let field = Field::new("r", inner.data_type().clone(), false);
    let wrapped: ArrayRef = Arc::new(StructArray::new(vec![field].into(), vec![inner], None));
    let nested = write(dir.path(), vec![wrapped]);
    declared_longer(&nested, 100_000_000);
    assert_eq!(convert_kind(&nested), Err("needs-memory".to_string()));
    assert_eq!(inspect_kind(&nested), Err("needs-memory".to_string()));
}
