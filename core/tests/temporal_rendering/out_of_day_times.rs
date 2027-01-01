use super::support::*;
use arrow::array::{
    ArrayRef, ListArray, Time32MillisecondArray, Time32SecondArray, Time64MicrosecondArray,
    Time64NanosecondArray,
};
use arrow::datatypes::Field;
use iqleb_core::{inspect, IqlebError, OutputFormat};
use std::sync::Arc;

const TIME_OUTPUTS: [OutputFormat; 4] = [
    OutputFormat::Csv,
    OutputFormat::Jsonl,
    OutputFormat::Parquet,
    OutputFormat::Xlsx,
];

const BINARY_KINDS: [Binary; 2] = [Binary::Arrow, Binary::Parquet];

fn time_cases() -> Vec<(ArrayRef, &'static str, &'static str)> {
    vec![
        (
            Arc::new(Time32SecondArray::from(vec![Some(86_400), Some(3_600)])),
            "Time32(Second)",
            "86400 s",
        ),
        (
            Arc::new(Time32MillisecondArray::from(vec![
                Some(86_400_000),
                Some(3_600_000),
            ])),
            "Time32(Millisecond)",
            "86400000 ms",
        ),
        (
            Arc::new(Time64MicrosecondArray::from(vec![Some(0), Some(-1)])),
            "Time64(Microsecond)",
            "-1 us",
        ),
        (
            Arc::new(Time64NanosecondArray::from(vec![
                Some(86_400_000_000_000),
                Some(0),
            ])),
            "Time64(Nanosecond)",
            "86400000000000 ns",
        ),
    ]
}

fn times_and_a_list_of_them() -> (ArrayRef, ArrayRef) {
    let times: ArrayRef = Arc::new(Time32MillisecondArray::from(vec![86_400_000, 1]));
    let list = ListArray::new(
        Arc::new(Field::new("item", times.data_type().clone(), true)),
        arrow::buffer::OffsetBuffer::from_lengths([2]),
        times.clone(),
        None,
    );
    (times, Arc::new(list))
}

fn assert_no_arrow_text(error: &IqlebError) {
    let message = error.to_string();
    assert!(!message.contains("Cast error"), "{message}");
    assert!(!message.contains("Failed to convert"), "{message}");
}

#[test]
fn out_of_day_times_are_refused_as_temporal_out_of_range_for_every_output() {
    for kind in BINARY_KINDS {
        for (array, datatype, value) in time_cases() {
            for to in TIME_OUTPUTS {
                let (error, path) = refusal_from(kind, &[id_and_time(array.clone())], to);
                assert_temporal_error(&error, &path, "t", datatype, value);
                assert_no_arrow_text(&error);
            }
        }
    }
}

#[test]
fn out_of_day_times_inside_lists_and_structs_name_their_column_path() {
    let (times, list) = times_and_a_list_of_them();
    for kind in BINARY_KINDS {
        for to in [OutputFormat::Csv, OutputFormat::Parquet] {
            let (error, path) = refusal_from(kind, &[one_column_batch("v", list.clone())], to);
            assert_temporal_error(&error, &path, "v", "Time32(Millisecond)", "86400000 ms");
            assert_no_arrow_text(&error);
            let (error, path) =
                refusal_from(kind, &[nested_temporal_batch("t", times.clone())], to);
            assert_temporal_error(
                &error,
                &path,
                "payload.t",
                "Time32(Millisecond)",
                "86400000 ms",
            );
        }
    }
}

#[test]
fn the_last_millisecond_of_the_day_and_midnight_still_convert() {
    for kind in BINARY_KINDS {
        let dir = tempfile::tempdir().expect("test directory");
        let times: ArrayRef = Arc::new(Time32MillisecondArray::from(vec![0, 86_399_999]));
        let input = fixture(dir.path(), kind, &[id_and_time(times)]);
        let csv = convert_to(&input, OutputFormat::Csv, "boundary");
        assert_eq!(
            std::fs::read_to_string(csv).expect("read csv"),
            "id,t\n1,00:00:00\n2,23:59:59.999\n"
        );
    }
}

#[test]
fn inspect_reports_schema_rows_and_a_marked_sample_for_out_of_day_times() {
    for kind in BINARY_KINDS {
        for (array, _, value) in time_cases() {
            let dir = tempfile::tempdir().expect("test directory");
            let input = fixture(dir.path(), kind, &[id_and_time(array)]);
            let inspection = inspect(&input, None).expect("inspect must survive out-of-day times");

            assert_eq!(inspection.row_count, Some(2));
            let names: Vec<_> = inspection.columns.iter().map(|c| c.name.as_str()).collect();
            assert_eq!(names, ["id", "t"]);
            let marked = format!("{value}{INFINITY_MARKER}");
            let cells = [&inspection.sample[0][1], &inspection.sample[1][1]];
            assert!(
                cells
                    .iter()
                    .any(|cell| cell.as_deref() == Some(marked.as_str())),
                "{cells:?}"
            );
            assert!(
                cells.iter().any(|cell| cell
                    .as_deref()
                    .is_some_and(|text| !text.contains(INFINITY_MARKER))),
                "{cells:?}"
            );
        }
    }
}

#[test]
fn inspect_marks_a_nested_out_of_day_time_and_still_reports_the_file() {
    let (_, list) = times_and_a_list_of_them();
    for kind in BINARY_KINDS {
        let dir = tempfile::tempdir().expect("test directory");
        let input = fixture(dir.path(), kind, &[one_column_batch("v", list.clone())]);
        let inspection = inspect(&input, None).expect("inspect must survive out-of-day times");

        assert_eq!(inspection.row_count, Some(1));
        assert_eq!(
            inspection.sample[0][0].as_deref(),
            Some(format!("86400000 ms{INFINITY_MARKER}").as_str())
        );
    }
}
