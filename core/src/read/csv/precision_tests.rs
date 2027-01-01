use super::{
    delivered, plain_decimal, strict_text, tallies, text_strict, QuotedPadding, CHANGED_DIGITS,
    DROPPED_ZONES,
};
use crate::format::CsvOptions;
use crate::note::NoteKind;
use arrow::array::{ArrayRef, RecordBatch, StringArray};
use arrow::datatypes::{DataType, Field, Schema, SchemaRef, TimeUnit};
use std::path::Path;
use std::sync::Arc;

#[test]
fn a_cell_past_twenty_bytes_is_left_to_the_exact_path() {
    assert_eq!(plain_decimal("0.1500000000000000000000"), None);
    assert_eq!(plain_decimal("1234567890123456.78901234"), None);
    assert_eq!(
        plain_decimal("-123456.78901234567"),
        Some((12_345_678_901_234_567, 11))
    );
    assert_eq!(plain_decimal("1.50000000000000000"), Some((15, 1)));
    assert_eq!(plain_decimal("1234567890123456"), None);
    assert_eq!(plain_decimal("1.234567890123456e5"), None);
}

#[test]
fn delivery_strips_the_counts_from_the_schema_and_tallies_them() {
    let schema: SchemaRef = Arc::new(Schema::new(vec![Field::new("v", DataType::Float64, true)]));
    let text = Arc::new(StringArray::from(vec![
        Some("99999999999999.99"),
        Some("1.5"),
    ])) as ArrayRef;
    let batch = RecordBatch::try_new(text_strict(&schema), vec![text]).unwrap();
    let padding = QuotedPadding::new(Path::new(""), &CsvOptions::default(), b',', 0);
    let decoded = strict_text(batch, &schema, 2, &padding).unwrap();
    assert!(decoded.schema().metadata().contains_key(CHANGED_DIGITS));
    let tallies = tallies(&schema);
    let handed_on = delivered(decoded, &schema, &tallies);
    assert_eq!(handed_on.schema(), schema);
    assert_eq!(
        tallies[0].1.pending().settled().unwrap().detail.count,
        Some(1)
    );
    assert_eq!(tallies[1].1.pending().settled(), None);
}

#[test]
fn a_dropped_utc_marker_is_counted_per_timestamp_column() {
    let schema: SchemaRef = Arc::new(Schema::new(vec![
        Field::new(
            "utc",
            DataType::Timestamp(TimeUnit::Microsecond, None),
            true,
        ),
        Field::new(
            "naive",
            DataType::Timestamp(TimeUnit::Microsecond, None),
            true,
        ),
    ]));
    let utc = Arc::new(StringArray::from(vec![
        Some("2024-03-15T12:34:56Z"),
        Some("2024-03-15 12:34:56+00:00"),
        Some("2024-03-15"),
        None,
    ])) as ArrayRef;
    let naive = Arc::new(StringArray::from(vec![
        Some("2024-03-15T12:34:56"),
        Some("2024-03-15 12:34"),
        Some("2024-03-15"),
        Some("2024-03-15T12:34:56.500"),
    ])) as ArrayRef;
    let batch = RecordBatch::try_new(text_strict(&schema), vec![utc, naive]).unwrap();
    let padding = QuotedPadding::new(Path::new(""), &CsvOptions::default(), b',', 0);
    let decoded = strict_text(batch, &schema, 2, &padding).unwrap();
    assert_eq!(decoded.schema().metadata()[DROPPED_ZONES], "0:2");
    let tallies = tallies(&schema);
    assert_eq!(delivered(decoded, &schema, &tallies).schema(), schema);
    let note = tallies[1].1.pending().settled().unwrap();
    assert_eq!(note.detail.kind, NoteKind::TimestampZoneDropped);
    assert_eq!(note.detail.columns, ["utc"]);
    assert_eq!(note.detail.count, Some(2));
    assert!(note.detail.kind.is_loss());
}
