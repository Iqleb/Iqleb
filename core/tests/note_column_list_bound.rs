use crate::common::ipc_file::ipc_file;
use crate::common::options::options_for;
use arrow::array::{
    ArrayRef, Decimal128Array, Float64Array, Int64Array, RecordBatch, StringArray,
    TimestampMicrosecondArray,
};
use arrow::datatypes::{DataType, Field, Schema};
use arrow::ipc::writer::FileWriter;
use iqleb_core::{convert, ConvertReport, NoteKind, OutputFormat};
use std::fs::File;
use std::path::Path;
use std::sync::Arc;

const COLUMNS: usize = 30;
const LISTED: usize = 12;
const FAR_MICROS: i64 = 253_370_764_800_000_001;

fn names() -> Vec<String> {
    (0..COLUMNS).map(|i| format!("c{i}")).collect()
}

fn same_column(array: ArrayRef) -> Vec<(String, ArrayRef)> {
    names()
        .into_iter()
        .map(|name| (name, array.clone()))
        .collect()
}

fn convert_columns(columns: Vec<(String, ArrayRef)>, to: OutputFormat) -> ConvertReport {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.arrow");
    let batch = RecordBatch::try_from_iter(columns).unwrap();
    std::fs::write(&input, ipc_file(&batch)).unwrap();
    convert_file(&input, dir.path(), to)
}

fn convert_file(input: &Path, dir: &Path, to: OutputFormat) -> ConvertReport {
    let options = options_for(to);
    convert(input, &dir.join("out.bin"), &options, |_| {}).unwrap()
}

fn note_of(report: &ConvertReport, kind: NoteKind) -> (String, Vec<String>, Option<u64>) {
    let index = report
        .note_details
        .iter()
        .position(|d| d.kind == kind)
        .expect("the note is present");
    let detail = &report.note_details[index];
    (
        report.notes[index].clone(),
        detail.columns.clone(),
        detail.count,
    )
}

fn assert_bounded(report: &ConvertReport, kind: NoteKind, total: u64, listed: &str) {
    let (text, columns, count) = note_of(report, kind);
    let first_unlisted = format!("'c{LISTED}'");
    assert!(
        text.contains(&format!("'c{}'", LISTED - 1)),
        "the twelfth column is named: {text}"
    );
    assert!(
        !text.contains(&first_unlisted),
        "the thirteenth column is not named: {text}"
    );
    assert!(
        text.contains(&format!(", and {} more", COLUMNS - LISTED)),
        "{text}"
    );
    assert!(text.contains(listed), "{text}");
    assert_eq!(columns, names());
    assert_eq!(count, Some(total));
    assert!(text.len() < 1500, "{} bytes", text.len());
}

fn big_integers() -> ArrayRef {
    Arc::new(Int64Array::from(vec![(1_i64 << 53) + 1]))
}

fn nans() -> ArrayRef {
    Arc::new(Float64Array::from(vec![f64::NAN, f64::INFINITY]))
}

#[test]
fn the_long_integer_note_lists_twelve_columns_and_counts_the_rest() {
    for to in [OutputFormat::Xlsx, OutputFormat::Ods] {
        let report = convert_columns(same_column(big_integers()), to);
        assert_bounded(
            &report,
            NoteKind::NumbersAsText,
            COLUMNS as u64,
            &format!("Wrote {COLUMNS} values as text"),
        );
    }
}

#[test]
fn the_decimal_note_lists_twelve_columns_and_counts_the_rest() {
    let wide: ArrayRef = Arc::new(
        Decimal128Array::from(vec![12_345_678_901_234_567_890_123_456_789_i128])
            .with_precision_and_scale(38, 9)
            .unwrap(),
    );
    let report = convert_columns(same_column(wide), OutputFormat::Xlsx);
    assert_bounded(
        &report,
        NoteKind::DecimalPrecision,
        COLUMNS as u64,
        &format!("Rounded {COLUMNS} decimals"),
    );
}

#[test]
fn the_timestamp_note_lists_twelve_columns_and_counts_the_rest() {
    let far: ArrayRef = Arc::new(TimestampMicrosecondArray::from(vec![
        FAR_MICROS,
        FAR_MICROS + 1,
    ]));
    let report = convert_columns(same_column(far), OutputFormat::Xlsx);
    assert_bounded(
        &report,
        NoteKind::TimestampPrecision,
        COLUMNS as u64 * 2,
        "Rounded 60 timestamps",
    );
}

#[test]
fn the_non_finite_notes_list_twelve_columns_and_count_the_rest() {
    for (to, kind) in [
        (OutputFormat::Xlsx, NoteKind::NonFiniteEmptied),
        (OutputFormat::Ods, NoteKind::NonFiniteEmptied),
        (OutputFormat::Json, NoteKind::NonFiniteAsText),
        (OutputFormat::Jsonl, NoteKind::NonFiniteAsText),
    ] {
        let report = convert_columns(same_column(nans()), to);
        assert_bounded(
            &report,
            kind,
            COLUMNS as u64 * 2,
            "60 NaN or infinite floats",
        );
    }
}

#[test]
fn the_empty_table_note_cuts_long_names() {
    let long = "n".repeat(500);
    let fields: Vec<Field> = (0..COLUMNS)
        .map(|i| Field::new(format!("{long}{i}"), DataType::Int64, true))
        .collect();
    let schema = Arc::new(Schema::new(fields));
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.arrow");
    let mut writer = FileWriter::try_new(File::create(&input).unwrap(), &schema).unwrap();
    writer.finish().unwrap();
    let report = convert_file(&input, dir.path(), OutputFormat::Json);
    let (text, columns, _) = note_of(&report, NoteKind::EmptyTableColumnsNotStored);
    assert_eq!(columns.len(), COLUMNS);
    assert!(text.contains(&format!("'{}…'", "n".repeat(40))), "{text}");
    assert!(!text.contains(&"n".repeat(41)), "{} bytes", text.len());
    assert!(text.contains(&format!(", and {} more", COLUMNS - LISTED)));
}

#[test]
fn the_type_change_note_cuts_long_names() {
    let long = "n".repeat(500);
    let decimals: ArrayRef = Arc::new(
        Decimal128Array::from(vec![150_i128])
            .with_precision_and_scale(10, 2)
            .unwrap(),
    );
    let columns = (0..COLUMNS)
        .map(|i| (format!("{long}{i}"), decimals.clone()))
        .collect();
    let report = convert_columns(columns, OutputFormat::Csv);
    let (text, listed, _) = note_of(&report, NoteKind::TypeNormalized);
    assert_eq!(listed.len(), COLUMNS);
    assert!(
        text.contains(&format!("{}… decimal128", "n".repeat(40))),
        "{text}"
    );
    assert!(!text.contains(&"n".repeat(41)), "{} bytes", text.len());
    assert!(text.contains(&format!("; and {} more", COLUMNS - LISTED)));
}

#[test]
fn a_note_for_long_numbers_cuts_a_long_name_and_keeps_the_count() {
    let long = "n".repeat(500);
    let report = convert_columns(vec![(long.clone(), big_integers())], OutputFormat::Xlsx);
    let (text, columns, count) = note_of(&report, NoteKind::NumbersAsText);
    assert!(
        text.contains(&format!("'{}…' (1)", "n".repeat(40))),
        "{text}"
    );
    assert!(!text.contains(&"n".repeat(41)));
    assert_eq!(columns, [long]);
    assert_eq!(count, Some(1));
}

#[test]
fn up_to_twelve_columns_are_listed_without_a_remainder() {
    let columns: Vec<(String, ArrayRef)> = same_column(big_integers())
        .into_iter()
        .take(LISTED)
        .collect();
    let report = convert_columns(columns, OutputFormat::Xlsx);
    let (text, listed, count) = note_of(&report, NoteKind::NumbersAsText);
    assert!(
        text.contains(&format!("'c{}' (1) so", LISTED - 1)),
        "{text}"
    );
    assert!(!text.contains(" more"), "{text}");
    assert_eq!(listed.len(), LISTED);
    assert_eq!(count, Some(LISTED as u64));
}

#[test]
fn the_empty_string_note_lists_twelve_columns_and_counts_the_rest() {
    let empty: ArrayRef = Arc::new(StringArray::from(vec!["", "x", ""]));
    let report = convert_columns(same_column(empty), OutputFormat::Csv);
    assert_bounded(
        &report,
        NoteKind::EmptyStringsAsNull,
        COLUMNS as u64 * 2,
        "Wrote 60 empty strings",
    );
}

#[test]
fn thousands_in_a_listed_count_keep_their_separator() {
    let many: ArrayRef = Arc::new(Int64Array::from(vec![(1_i64 << 53) + 1; 1_234]));
    let report = convert_columns(vec![("c0".to_string(), many)], OutputFormat::Xlsx);
    let (text, _, count) = note_of(&report, NoteKind::NumbersAsText);
    assert!(text.contains("'c0' (1,234)"), "{text}");
    assert_eq!(count, Some(1_234));
}

#[test]
fn the_empty_string_note_cuts_long_names() {
    let long = "n".repeat(500);
    let empty: ArrayRef = Arc::new(StringArray::from(vec![""]));
    let report = convert_columns(vec![(long, empty)], OutputFormat::Csv);
    let (text, _, _) = note_of(&report, NoteKind::EmptyStringsAsNull);
    assert!(
        text.contains(&format!("'{}…' (1)", "n".repeat(40))),
        "{text}"
    );
    assert!(!text.contains(&"n".repeat(41)));
}

#[test]
fn the_empty_object_note_lists_twelve_columns_and_counts_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let object = names()
        .into_iter()
        .map(|name| format!("\"{name}\":{{}}"))
        .collect::<Vec<_>>()
        .join(",");
    let input = dir.path().join("in.jsonl");
    std::fs::write(&input, format!("{{{object}}}\n")).unwrap();
    let report = convert_file(&input, dir.path(), OutputFormat::Parquet);
    let (text, columns, _) = note_of(&report, NoteKind::EmptyObjects);
    assert_eq!(columns, names());
    assert!(
        text.contains(&format!(", and {} more", COLUMNS - LISTED)),
        "{text}"
    );
    assert!(!text.contains(&format!("'c{LISTED}'")), "{text}");
}

#[test]
fn the_empty_object_note_cuts_long_names() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.jsonl");
    std::fs::write(&input, format!("{{\"{}\":{{}}}}\n", "n".repeat(500))).unwrap();
    let report = convert_file(&input, dir.path(), OutputFormat::Parquet);
    let (text, _, _) = note_of(&report, NoteKind::EmptyObjects);
    assert!(text.contains(&format!("'{}…'", "n".repeat(40))), "{text}");
    assert!(!text.contains(&"n".repeat(41)));
}
