use crate::common::ipc_file::ipc_file;
use crate::common::{convert_to, inspect, write_file};
use arrow::array::{
    Array, ArrayRef, Decimal128Array, DictionaryArray, DurationMillisecondArray, Int32Array,
    IntervalYearMonthArray, RecordBatch, RunArray,
};
use arrow::datatypes::Int32Type;
use calamine::{open_workbook_auto, Data, Reader};
use iqleb_core::OutputFormat;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn dictionary(values: &ArrayRef) -> ArrayRef {
    let keys = Int32Array::from(vec![Some(1), Some(1), Some(0), None, Some(2)]);
    Arc::new(DictionaryArray::<Int32Type>::try_new(keys, values.clone()).unwrap())
}

fn run_ends(values: &ArrayRef) -> ArrayRef {
    let ends = Int32Array::from(vec![2, 3, 4, 5]);
    let order = Int32Array::from(vec![Some(1), Some(0), None, Some(2)]);
    let values = arrow::compute::take(values, &order, None).unwrap();
    Arc::new(RunArray::<Int32Type>::try_new(&ends, &values).unwrap())
}

fn plain(values: &ArrayRef) -> ArrayRef {
    arrow::compute::cast(&dictionary(values), values.data_type()).unwrap()
}

fn decimals(scale: i8) -> ArrayRef {
    Arc::new(
        Decimal128Array::from(vec![0, 1250, -999])
            .with_precision_and_scale(6, scale)
            .unwrap(),
    )
}

fn file(dir: &Path, column: ArrayRef) -> PathBuf {
    let batch = RecordBatch::try_from_iter_with_nullable([("v", column, true)]).unwrap();
    write_file(dir, "in.arrow", ipc_file(&batch))
}

fn jsonl_of(column: ArrayRef) -> String {
    let dir = tempfile::tempdir().unwrap();
    let path = file(dir.path(), column);
    std::fs::read_to_string(convert_to(&path, OutputFormat::Jsonl)).unwrap()
}

fn xlsx_cells(column: ArrayRef) -> Vec<Data> {
    let dir = tempfile::tempdir().unwrap();
    let xlsx = convert_to(&file(dir.path(), column), OutputFormat::Xlsx);
    let mut workbook = open_workbook_auto(&xlsx).unwrap();
    let sheet = workbook.worksheet_range_at(0).unwrap().unwrap();
    sheet.rows().skip(1).map(|row| row[0].clone()).collect()
}

#[test]
fn encoded_decimals_are_number_cells_in_xlsx() {
    let expected = xlsx_cells(plain(&decimals(2)));
    assert_eq!(expected.len(), 5);
    for (row, number) in [(0, 12.5), (1, 12.5), (2, 0.0), (4, -9.99)] {
        assert_eq!(expected[row], Data::Float(number));
    }
    assert_eq!(xlsx_cells(dictionary(&decimals(2))), expected);
    assert_eq!(xlsx_cells(run_ends(&decimals(2))), expected);
}

#[test]
fn encoded_decimals_have_the_text_of_plain_ones() {
    for (scale, first, zero) in [(2, "12.50", "0.00"), (-2, "125000", "0")] {
        let values = decimals(scale);
        let expected = jsonl_of(plain(&values));
        assert!(expected.starts_with(&format!(
            "{{\"v\":\"{first}\"}}\n{{\"v\":\"{first}\"}}\n{{\"v\":\"{zero}\"}}\n{{\"v\":null}}\n"
        )));
        assert_eq!(jsonl_of(dictionary(&values)), expected);
        assert_eq!(jsonl_of(run_ends(&values)), expected);
    }
}

#[test]
fn encoded_durations_and_intervals_have_the_text_of_plain_ones() {
    let durations: ArrayRef = Arc::new(DurationMillisecondArray::from(vec![0, 1500, 7_200_000]));
    let intervals: ArrayRef = Arc::new(IntervalYearMonthArray::from(vec![0, 14, 1]));
    for (values, first) in [(durations, "PT1.5S"), (intervals, "P1Y2M")] {
        let expected = jsonl_of(plain(&values));
        assert!(expected.starts_with(&format!("{{\"v\":\"{first}\"}}\n")));
        assert_eq!(jsonl_of(dictionary(&values)), expected);
        assert_eq!(jsonl_of(run_ends(&values)), expected);
    }
}

#[test]
fn inspect_orders_encoded_decimals_and_durations_by_value() {
    let decimals: ArrayRef = Arc::new(
        Decimal128Array::from(vec![900, 1000, 200])
            .with_precision_and_scale(6, 2)
            .unwrap(),
    );
    let durations: ArrayRef = Arc::new(DurationMillisecondArray::from(vec![9000, 10_000, 2000]));
    for (values, min, max) in [(decimals, "2.00", "10.00"), (durations, "PT2S", "PT10S")] {
        for column in [plain(&values), dictionary(&values), run_ends(&values)] {
            let dir = tempfile::tempdir().unwrap();
            let info = inspect(&file(dir.path(), column));
            assert_eq!(info.columns[0].stats.min.as_deref(), Some(min));
            assert_eq!(info.columns[0].stats.max.as_deref(), Some(max));
        }
    }
}
