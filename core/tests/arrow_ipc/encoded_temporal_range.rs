use crate::common::ipc_file::ipc_file;
use crate::common::options::options_for;
use crate::common::{inspect, write_file};
use arrow::array::{
    ArrayRef, Date64Array, DictionaryArray, Int32Array, RecordBatch, RunArray,
    Time32MillisecondArray, Time32SecondArray, Time64MicrosecondArray, Time64NanosecondArray,
    TimestampMillisecondArray, TimestampSecondArray,
};
use arrow::datatypes::Int32Type;
use iqleb_core::{convert, IqlebError, OutputFormat};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const KEYS: [Option<i32>; 5] = [Some(0), Some(0), None, Some(1), Some(0)];

fn dictionary(values: &ArrayRef, keys: &[Option<i32>]) -> ArrayRef {
    let keys = Int32Array::from(keys.to_vec());
    Arc::new(DictionaryArray::<Int32Type>::try_new(keys, values.clone()).unwrap())
}

fn plain(values: &ArrayRef, keys: &[Option<i32>]) -> ArrayRef {
    arrow::compute::take(values, &Int32Array::from(keys.to_vec()), None).unwrap()
}

fn run_ends(values: &ArrayRef, keys: &[Option<i32>]) -> ArrayRef {
    let ends = Int32Array::from_iter_values(1..=keys.len() as i32);
    Arc::new(RunArray::<Int32Type>::try_new(&ends, &plain(values, keys)).unwrap())
}

fn arrow_file(dir: &Path, column: ArrayRef) -> PathBuf {
    let batch = RecordBatch::try_from_iter_with_nullable([("v", column, true)]).unwrap();
    write_file(dir, "in.arrow", ipc_file(&batch))
}

fn outcome(column: ArrayRef) -> Result<String, (String, String, String)> {
    let dir = tempfile::tempdir().unwrap();
    let input = arrow_file(dir.path(), column);
    let output = dir.path().join("out.jsonl");
    match convert(&input, &output, &options_for(OutputFormat::Jsonl), |_| {}) {
        Ok(_) => Ok(std::fs::read_to_string(output).unwrap()),
        Err(IqlebError::TemporalOutOfRange {
            column,
            datatype,
            value,
            ..
        }) => Err((column, datatype.to_string(), value)),
        Err(other) => panic!("{other}"),
    }
}

fn out_of_range_cases() -> Vec<(ArrayRef, &'static str, &'static str)> {
    vec![
        (
            Arc::new(Time32SecondArray::from(vec![0, 86_400])),
            "Time32(Second)",
            "86400 s",
        ),
        (
            Arc::new(Time32MillisecondArray::from(vec![0, -1])),
            "Time32(Millisecond)",
            "-1 ms",
        ),
        (
            Arc::new(Time64MicrosecondArray::from(vec![0, 86_400_000_000])),
            "Time64(Microsecond)",
            "86400000000 us",
        ),
        (
            Arc::new(Time64NanosecondArray::from(vec![0, -1])),
            "Time64(Nanosecond)",
            "-1 ns",
        ),
        (
            Arc::new(TimestampSecondArray::from(vec![0, i64::MAX])),
            "Timestamp(Second)",
            "9223372036854775807",
        ),
        (
            Arc::new(TimestampSecondArray::from(vec![0, i64::MAX]).with_timezone("+02:00")),
            "Timestamp(Second)",
            "9223372036854775807",
        ),
        (
            Arc::new(TimestampMillisecondArray::from(vec![0, i64::MIN])),
            "Timestamp(Millisecond)",
            "-9223372036854775808",
        ),
        (
            Arc::new(Date64Array::from(vec![0, i64::MAX])),
            "Date64",
            "9223372036854775807",
        ),
    ]
}

#[test]
fn encoded_out_of_range_values_are_refused_like_plain_ones() {
    for (values, datatype, value) in out_of_range_cases() {
        let refused = Err(("v".into(), datatype.into(), value.into()));
        assert_eq!(outcome(plain(&values, &KEYS)), refused);
        assert_eq!(outcome(dictionary(&values, &KEYS)), refused);
        assert_eq!(outcome(run_ends(&values, &KEYS)), refused);
    }
}

#[test]
fn an_out_of_range_dictionary_value_that_no_row_uses_does_not_matter() {
    let keys = [Some(0), None, Some(0)];
    for (values, _, _) in out_of_range_cases() {
        let expected = outcome(plain(&values, &keys));
        assert!(expected.is_ok());
        assert_eq!(outcome(dictionary(&values, &keys)), expected);
    }
}

#[test]
fn inspect_marks_encoded_out_of_day_times_like_plain_ones() {
    let values: ArrayRef = Arc::new(Time32SecondArray::from(vec![3_600, 86_400]));
    let sample = |column| {
        let dir = tempfile::tempdir().unwrap();
        inspect(&arrow_file(dir.path(), column)).sample
    };
    let expected = sample(plain(&values, &KEYS));
    assert!(format!("{expected:?}").contains("86400 s (out of range)"));
    assert_eq!(sample(dictionary(&values, &KEYS)), expected);
    assert_eq!(sample(run_ends(&values, &KEYS)), expected);
}
