use arrow::array::{ArrayRef, Decimal128Array, Decimal256Array, RecordBatch, StructArray};
use arrow::datatypes::{i256, DataType, Field, Schema};
use arrow::ipc::writer::FileWriter;
use calamine::{open_workbook_auto, Data, Reader};
use iqleb_core::OutputFormat;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::common::{convert_to, inspect};

const WIDE: [i128; 5] = [12810, 999, -12810, 100000, 5];

fn write_ipc(dir: &Path, columns: Vec<(&str, ArrayRef)>) -> PathBuf {
    let fields: Vec<Field> = columns
        .iter()
        .map(|(name, array)| Field::new(*name, array.data_type().clone(), true))
        .collect();
    let batch = RecordBatch::try_new(
        Arc::new(Schema::new(fields)),
        columns.into_iter().map(|(_, array)| array).collect(),
    )
    .unwrap();
    let path = dir.join("wide.arrow");
    let mut writer =
        FileWriter::try_new(fs::File::create(&path).unwrap(), &batch.schema()).unwrap();
    writer.write(&batch).unwrap();
    writer.finish().unwrap();
    path
}

fn decimal128(values: &[i128], precision: u8, scale: i8) -> ArrayRef {
    Arc::new(
        Decimal128Array::from(values.to_vec())
            .with_data_type(DataType::Decimal128(precision, scale)),
    )
}

fn decimal256(values: &[i256], precision: u8, scale: i8) -> ArrayRef {
    Arc::new(
        Decimal256Array::from(values.to_vec())
            .with_data_type(DataType::Decimal256(precision, scale)),
    )
}

fn lines(path: &Path) -> Vec<String> {
    fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect()
}

#[test]
fn a_decimal128_wider_than_its_precision_keeps_every_digit_in_csv() {
    let dir = tempfile::tempdir().unwrap();
    let source = write_ipc(dir.path(), vec![("d", decimal128(&WIDE, 3, 2))]);
    assert_eq!(
        lines(&convert_to(&source, OutputFormat::Csv)),
        ["d", "128.10", "9.99", "-128.10", "1000.00", "0.05"]
    );
}

#[test]
fn a_decimal128_wider_than_its_precision_keeps_every_digit_in_jsonl() {
    let dir = tempfile::tempdir().unwrap();
    let source = write_ipc(dir.path(), vec![("d", decimal128(&WIDE, 3, 2))]);
    assert_eq!(
        lines(&convert_to(&source, OutputFormat::Jsonl)),
        [
            r#"{"d":"128.10"}"#,
            r#"{"d":"9.99"}"#,
            r#"{"d":"-128.10"}"#,
            r#"{"d":"1000.00"}"#,
            r#"{"d":"0.05"}"#
        ]
    );
}

#[test]
fn a_decimal256_wider_than_its_precision_keeps_every_digit() {
    let dir = tempfile::tempdir().unwrap();
    let huge = i256::from_i128(i128::MAX)
        .checked_mul(i256::from_i128(1000))
        .unwrap();
    let values = [i256::from_i128(12810), huge, huge.wrapping_neg()];
    let source = write_ipc(dir.path(), vec![("d", decimal256(&values, 3, 2))]);
    assert_eq!(
        lines(&convert_to(&source, OutputFormat::Csv)),
        [
            "d",
            "128.10",
            "1701411834604692317316873037158841057270.00",
            "-1701411834604692317316873037158841057270.00"
        ]
    );
}

#[test]
fn a_decimal128_with_thirty_nine_digits_keeps_all_of_them() {
    let dir = tempfile::tempdir().unwrap();
    let source = write_ipc(
        dir.path(),
        vec![("d", decimal128(&[i128::MAX, i128::MIN], 38, 2))],
    );
    assert_eq!(
        lines(&convert_to(&source, OutputFormat::Csv)),
        [
            "d",
            "1701411834604692317316873037158841057.27",
            "-1701411834604692317316873037158841057.28"
        ]
    );
}

#[test]
fn a_negative_scale_decimal_wider_than_its_precision_keeps_every_digit() {
    let dir = tempfile::tempdir().unwrap();
    let source = write_ipc(
        dir.path(),
        vec![
            ("a", decimal128(&[12345, -12345, 0], 2, -2)),
            (
                "b",
                decimal256(
                    &[i256::from_i128(12345), i256::from_i128(7), i256::ZERO],
                    2,
                    -2,
                ),
            ),
        ],
    );
    assert_eq!(
        lines(&convert_to(&source, OutputFormat::Csv)),
        ["a,b", "1234500,1234500", "-1234500,700", "0,0"]
    );
}

#[test]
fn a_scale_larger_than_the_precision_keeps_every_digit() {
    let dir = tempfile::tempdir().unwrap();
    let source = write_ipc(dir.path(), vec![("d", decimal128(&[12345, -5, 0], 2, 5))]);
    assert_eq!(
        lines(&convert_to(&source, OutputFormat::Csv)),
        ["d", "0.12345", "-0.00005", "0.00000"]
    );
}

#[test]
fn inspect_reports_the_exact_extremes_of_a_wide_decimal() {
    let dir = tempfile::tempdir().unwrap();
    let source = write_ipc(dir.path(), vec![("d", decimal128(&WIDE, 3, 2))]);
    let stats = &inspect(&source).columns[0].stats;
    assert_eq!(stats.min.as_deref(), Some("-128.10"));
    assert_eq!(stats.max.as_deref(), Some("1000.00"));
}

#[test]
fn a_wide_decimal_is_a_number_with_every_digit_in_xlsx() {
    let dir = tempfile::tempdir().unwrap();
    let source = write_ipc(dir.path(), vec![("d", decimal128(&WIDE, 3, 2))]);
    let xlsx = convert_to(&source, OutputFormat::Xlsx);
    let mut workbook = open_workbook_auto(&xlsx).unwrap();
    let sheet = workbook.worksheet_range_at(0).unwrap().unwrap();
    let cells: Vec<f64> = sheet
        .rows()
        .skip(1)
        .map(|row| match &row[0] {
            Data::Float(number) => *number,
            other => panic!("expected a number, got {other:?}"),
        })
        .collect();
    assert_eq!(cells, [128.1, 9.99, -128.1, 1000.0, 0.05]);
}

#[test]
fn a_wide_decimal_keeps_every_digit_through_parquet_and_arrow_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let source = write_ipc(dir.path(), vec![("d", decimal128(&WIDE, 3, 2))]);
    let expected = ["d", "128.10", "9.99", "-128.10", "1000.00", "0.05"];
    let parquet = convert_to(&source, OutputFormat::Parquet);
    assert_eq!(lines(&convert_to(&parquet, OutputFormat::Csv)), expected);
    let arrow = convert_to(&parquet, OutputFormat::Arrow);
    assert_eq!(lines(&convert_to(&arrow, OutputFormat::Csv)), expected);
}

#[test]
fn a_wide_decimal_inside_a_struct_keeps_every_digit() {
    let dir = tempfile::tempdir().unwrap();
    let leaf = Field::new("v", DataType::Decimal128(3, 2), true);
    let nested: ArrayRef = Arc::new(StructArray::new(
        vec![leaf].into(),
        vec![decimal128(&WIDE[..2], 3, 2)],
        None,
    ));
    let source = write_ipc(dir.path(), vec![("s", nested)]);
    assert_eq!(
        lines(&convert_to(&source, OutputFormat::Jsonl)),
        [r#"{"s":"{\"v\":128.10}"}"#, r#"{"s":"{\"v\":9.99}"}"#]
    );
}

#[test]
fn a_zero_scale_decimal_wider_than_its_precision_keeps_every_digit() {
    let dir = tempfile::tempdir().unwrap();
    let source = write_ipc(
        dir.path(),
        vec![
            ("a", decimal128(&[12810, -5, 0], 3, 0)),
            (
                "b",
                decimal256(
                    &[i256::from_i128(12810), i256::from_i128(-5), i256::ZERO],
                    3,
                    0,
                ),
            ),
        ],
    );
    assert_eq!(
        lines(&convert_to(&source, OutputFormat::Csv)),
        ["a,b", "12810,12810", "-5,-5", "0,0"]
    );
}
