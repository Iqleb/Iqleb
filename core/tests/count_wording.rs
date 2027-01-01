use crate::common::options::options_for;
use crate::common::parquet_footer::parquet_bytes;
use arrow::array::TimestampMicrosecondArray;
use arrow::array::{ArrayRef, Decimal128Array, Float64Array, Int64Array, RecordBatch, StringArray};
use arrow::datatypes::{DataType, Field, Schema};
use iqleb_core::{convert, IqlebError, OutputFormat};
use std::path::Path;
use std::sync::Arc;

const COUNTS: [(usize, &str); 3] = [(1, ""), (2, "s"), (1000, "s")];

fn parquet_of(dir: &Path, columns: Vec<(String, ArrayRef)>) -> std::path::PathBuf {
    let batch = RecordBatch::try_from_iter(columns).unwrap();
    let input = dir.join("in.parquet");
    std::fs::write(&input, parquet_bytes(&batch, None)).unwrap();
    input
}

fn single(dir: &Path, name: &str, array: ArrayRef) -> std::path::PathBuf {
    parquet_of(dir, vec![(name.to_string(), array)])
}

fn notes_of(input: &Path, dir: &Path, to: OutputFormat) -> Vec<String> {
    let options = options_for(to);
    let out = dir.join(format!("out.{}", to.extension()));
    convert(input, &out, &options, |_| {}).unwrap().notes
}

fn grouped(n: usize) -> String {
    if n >= 1000 {
        format!("{},{:03}", n / 1000, n % 1000)
    } else {
        n.to_string()
    }
}

fn refusal_of(input: &Path, dir: &Path, to: OutputFormat) -> String {
    let options = options_for(to);
    let out = dir.join(format!("refused.{}", to.extension()));
    convert(input, &out, &options, |_| {})
        .unwrap_err()
        .to_string()
}

#[test]
fn long_number_note_follows_the_count() {
    for to in [OutputFormat::Xlsx, OutputFormat::Ods] {
        for (n, s) in COUNTS {
            let dir = tempfile::tempdir().unwrap();
            let input = single(
                dir.path(),
                "i",
                Arc::new(Int64Array::from(vec![(1_i64 << 53) + 1; n])),
            );
            let notes = notes_of(&input, dir.path(), to);
            assert!(
                notes[0].starts_with(&format!(
                    "Wrote {} value{s} as text in 'i' ({}) so every digit is kept — ",
                    grouped(n),
                    grouped(n)
                )),
                "{to:?} {n}: {notes:?}"
            );
        }
    }
}

#[test]
fn decimal_rounding_note_follows_the_count() {
    for (n, s) in COUNTS {
        let dir = tempfile::tempdir().unwrap();
        let array = Decimal128Array::from(vec![1_234_567_890_123_456_789_i128; n])
            .with_precision_and_scale(20, 2)
            .unwrap();
        let input = single(dir.path(), "d", Arc::new(array));
        let notes = notes_of(&input, dir.path(), OutputFormat::Xlsx);
        assert!(
            notes[0].starts_with(&format!(
                "Rounded {} decimal{s} to the nearest double-precision number in 'd' ({}) — ",
                grouped(n),
                grouped(n)
            )),
            "{n}: {notes:?}"
        );
    }
}

#[test]
fn timestamp_rounding_note_follows_the_count() {
    for n in [1_usize, 2, 3000] {
        let dir = tempfile::tempdir().unwrap();
        let micros: Vec<i64> = (0..n as i64)
            .map(|i| 221_845_392_000_000_001 + i * 2)
            .collect();
        let input = single(
            dir.path(),
            "t",
            Arc::new(TimestampMicrosecondArray::from(micros)),
        );
        let options = options_for(OutputFormat::Xlsx);
        let report = convert(&input, &dir.path().join("o.xlsx"), &options, |_| {}).unwrap();
        let count = report.note_details[0].count.unwrap() as usize;
        let plural = if count == 1 { "" } else { "s" };
        let expected = format!(
            "Rounded {} timestamp{plural} to the nearest representable Excel date serial in 't' ({}) — ",
            grouped(count),
            grouped(count)
        );
        assert!(
            report.notes[0].starts_with(&expected),
            "{n}: {:?}",
            report.notes
        );
        assert!(n != 3000 || count > 999, "{count}");
    }
}

#[test]
fn non_finite_note_follows_the_count_in_every_writer() {
    let cases = [
        (OutputFormat::Xlsx, "as empty cells"),
        (OutputFormat::Ods, "as empty cells"),
        (OutputFormat::Json, "as the text"),
        (OutputFormat::Jsonl, "as the text"),
    ];
    for (to, tail) in cases {
        for (n, s) in COUNTS {
            let dir = tempfile::tempdir().unwrap();
            let input = single(
                dir.path(),
                "f",
                Arc::new(Float64Array::from(vec![f64::NAN; n])),
            );
            let notes = notes_of(&input, dir.path(), to);
            assert!(
                notes[0].starts_with(&format!(
                    "Wrote {} NaN or infinite float{s} {tail}",
                    grouped(n)
                )) && notes[0].contains(&format!("'f' ({})", grouped(n))),
                "{to:?} {n}: {notes:?}"
            );
        }
    }
}

#[test]
fn several_columns_follow_the_total() {
    let dir = tempfile::tempdir().unwrap();
    let input = parquet_of(
        dir.path(),
        vec![
            (
                "a".into(),
                Arc::new(Float64Array::from(vec![f64::NAN])) as ArrayRef,
            ),
            (
                "b".into(),
                Arc::new(Float64Array::from(vec![f64::NAN])) as ArrayRef,
            ),
        ],
    );
    let notes = notes_of(&input, dir.path(), OutputFormat::Xlsx);
    assert!(
        notes[0].starts_with("Wrote 2 NaN or infinite floats as empty cells in 'a' (1), 'b' (1)"),
        "{notes:?}"
    );
}

#[test]
fn empty_string_note_groups_its_count() {
    let dir = tempfile::tempdir().unwrap();
    let values = StringArray::from(vec![""; 1000]);
    let schema = Schema::new(vec![Field::new("s", DataType::Utf8, true)]);
    let batch = RecordBatch::try_new(Arc::new(schema), vec![Arc::new(values)]).unwrap();
    let input = dir.path().join("in.parquet");
    std::fs::write(&input, parquet_bytes(&batch, None)).unwrap();
    let notes = notes_of(&input, dir.path(), OutputFormat::Csv);
    let joined = notes.join("\n");
    assert!(
        joined.contains("Wrote 1,000 empty strings as empty cells in 's' (1,000)"),
        "{joined}"
    );
}

fn wide(dir: &Path, columns: usize) -> std::path::PathBuf {
    parquet_of(
        dir,
        (0..columns)
            .map(|i| {
                (
                    format!("c{i}"),
                    Arc::new(Int64Array::from(vec![1])) as ArrayRef,
                )
            })
            .collect(),
    )
}

#[test]
fn column_limit_refusals_group_the_count() {
    let dir = tempfile::tempdir().unwrap();
    let input = wide(dir.path(), 16_385);
    assert_eq!(
        refusal_of(&input, dir.path(), OutputFormat::Xlsx),
        "Excel format supports up to 16,384 columns; this file has 16,385 columns. Convert to CSV or Parquet instead."
    );
    assert_eq!(
        refusal_of(&input, dir.path(), OutputFormat::Ods),
        format!(
            "Failed while writing '{}': ODS output holds at most 16,384 columns; this file has 16,385. Convert to CSV or Parquet instead.",
            dir.path().join("refused.ods").display()
        )
    );
    assert_eq!(
        refusal_of(&input, dir.path(), OutputFormat::Json),
        "JSON and JSONL output supports up to 4,096 columns, the most Iqleb can read back; this file has 16,385 columns. Convert to CSV, Parquet, or Arrow instead."
    );
}

#[test]
fn cell_length_refusal_groups_the_count() {
    let dir = tempfile::tempdir().unwrap();
    let input = single(
        dir.path(),
        "s",
        Arc::new(StringArray::from(vec!["x".repeat(33_000)])),
    );
    let message = refusal_of(&input, dir.path(), OutputFormat::Xlsx);
    assert!(
        message.contains("holds 33,000 characters in record 1"),
        "{message}"
    );
}

#[test]
fn field_limit_detail_groups_the_limit() {
    let dir = tempfile::tempdir().unwrap();
    let fields: Vec<String> = (0..5000).map(|i| format!("\"k{i}\":{i}")).collect();
    let input = dir.path().join("many.jsonl");
    std::fs::write(&input, format!("{{{}}}\n", fields.join(","))).unwrap();
    let message = refusal_of(&input, dir.path(), OutputFormat::Csv);
    assert!(message.contains("more than 4,096 fields"), "{message}");
}

#[test]
fn index_refusals_pick_singular_or_plural_from_the_count() {
    for (count, sheets, tables) in [
        (0, "0 sheets", "0 tables"),
        (1, "1 sheet", "1 table"),
        (2, "2 sheets", "2 tables"),
        (1000, "1,000 sheets", "1,000 tables"),
    ] {
        assert_eq!(
            IqlebError::SheetIndexOutOfRange { index: 4, count }.to_string(),
            format!("Sheet index 4 is out of range — this workbook has {sheets}.")
        );
        assert_eq!(
            IqlebError::TableIndexOutOfRange { index: 4, count }.to_string(),
            format!("Table index 4 is out of range — this database has {tables}.")
        );
    }
}

#[test]
fn error_fields_stay_numeric() {
    assert_eq!(
        IqlebError::ExcelColumnLimit { columns: 16_385 }.fields(),
        vec![("columns", "16385".to_string())]
    );
    assert_eq!(
        IqlebError::SheetIndexOutOfRange {
            index: 4,
            count: 1000
        }
        .fields(),
        vec![("index", "4".to_string()), ("count", "1000".to_string())]
    );
}

#[test]
fn verification_mismatch_picks_singular_or_plural_from_each_count() {
    let message = IqlebError::VerifyMismatch {
        output: "o.csv".into(),
        expected_rows: 1,
        actual_rows: 1000,
        expected_columns: 2,
        actual_columns: 1,
    }
    .to_string();
    assert!(
        message.contains("reported 1 row and 2 columns, but re-reading the output found 1,000 rows and 1 column."),
        "{message}"
    );
}
