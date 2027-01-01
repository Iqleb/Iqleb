use crate::common::options::options_for;
use crate::common::parquet_footer::parquet_bytes;
use std::path::Path;
use std::sync::Arc;

use arrow::array::{
    ArrayRef, Float64Array, RecordBatch, TimestampMicrosecondArray, TimestampNanosecondArray,
    TimestampSecondArray,
};
use iqleb_core::{convert, NoteDetail, NoteKind, OutputFormat};

fn details(columns: Vec<(&str, ArrayRef)>, to: OutputFormat) -> Vec<NoteDetail> {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.parquet");
    let batch = RecordBatch::try_from_iter_with_nullable(
        columns
            .into_iter()
            .map(|(name, values)| (name, values, true)),
    )
    .unwrap();
    std::fs::write(&input, parquet_bytes(&batch, None)).unwrap();
    let options = options_for(to);
    let output: &Path = &dir.path().join("out");
    convert(&input, output, &options, |_| {})
        .unwrap()
        .note_details
}

fn columns() -> Vec<(&'static str, ArrayRef)> {
    let micros = [Some(-1), Some(1_000), Some(1_500), None, Some(999_999)];
    let nanos = [Some(2_000), Some(1_000_000), None, None, Some(0)];
    vec![
        (
            "micros",
            Arc::new(TimestampMicrosecondArray::from(micros.to_vec())),
        ),
        ("whole", Arc::new(TimestampSecondArray::from(vec![1; 5]))),
        (
            "nanos",
            Arc::new(TimestampNanosecondArray::from(nanos.to_vec())),
        ),
        ("ratio", Arc::new(Float64Array::from(vec![f64::NAN; 5]))),
    ]
}

#[test]
fn bson_reports_each_column_whose_timestamps_lose_digits() {
    let details = details(columns(), OutputFormat::Bson);
    let precision: Vec<_> = details
        .iter()
        .filter(|detail| detail.kind == NoteKind::TimestampPrecision)
        .collect();
    assert_eq!(precision.len(), 1, "{details:?}");
    assert_eq!(precision[0].columns, ["micros", "nanos"]);
    assert_eq!(precision[0].count, Some(4));
    assert!(precision[0].kind.is_loss());
    assert!(details
        .iter()
        .any(|detail| detail.kind == NoteKind::NonFiniteAsText));
}

#[test]
fn whole_milliseconds_and_the_other_formats_add_no_note() {
    let whole: ArrayRef = Arc::new(TimestampMicrosecondArray::from(vec![-1_000, 0, 1_000]));
    assert!(details(vec![("at", whole)], OutputFormat::Bson).is_empty());
    for to in [OutputFormat::Msgpack, OutputFormat::Cbor] {
        assert!(details(columns(), to)
            .iter()
            .all(|detail| detail.kind != NoteKind::TimestampPrecision));
    }
}
