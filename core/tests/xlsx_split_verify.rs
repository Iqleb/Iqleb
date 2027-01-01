use arrow::array::{
    ArrayRef, Date32Array, Decimal128Array, Int64Array, RecordBatch, StringArray,
    TimestampMicrosecondArray, UInt64Array,
};
use iqleb_core::{
    check_published, convert, convert_with_cancellation, ConversionCancellation, ConvertOptions,
    ConvertReport, InputFormat, IqlebError, NoteKind, OutputFormat, TableSplit,
};
use parquet::arrow::ArrowWriter;
use rust_xlsxwriter::Workbook;
use std::num::NonZeroU32;
use std::path::Path;
use std::sync::Arc;

const MESSY: &str = "n,f,b,d,t,text\n\
1,0.1,true,1900-01-01,2024-01-31T10:20:30.123456,plain\n\
9007199254740993,-0.0,false,1900-02-28,1999-12-31T23:59:59.999999,\" lead and trail \"\n\
-5,1e300,true,1900-03-01,1970-01-01T00:00:00,\"line\nbreak\r\nand\ttab\"\n\
,,,,,\n\
0,NaN,,9999-12-31,,_x000D_ and <&> \u{1F600} \u{062F}\n\
7,inf,false,2024-02-29,2024-02-29T12:00:00,=1+1\n";

fn verified(input: &Path, split: TableSplit) -> ConvertReport {
    let options = ConvertOptions {
        to: OutputFormat::Xlsx,
        split: Some(split.clone()),
        verify_values: true,
        ..Default::default()
    };
    let output = input.with_extension("xlsx");
    let report = convert(input, &output, &options, |_| {})
        .unwrap_or_else(|error| panic!("{split:?}: {error}"));
    assert_eq!(report.verification, Some("values"));
    assert!(report.sheets.len() > 1);
    report
}

fn stored_as_text(report: &ConvertReport) -> Vec<(Vec<String>, Option<u64>)> {
    report
        .note_details
        .iter()
        .filter(|detail| detail.kind == NoteKind::NumbersAsText)
        .map(|detail| (detail.columns.clone(), detail.count))
        .collect()
}

#[test]
fn long_numbers_stored_as_text_pass_the_value_check_on_every_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.parquet");
    let whole = Decimal128Array::from(vec![123_456_789_012_345_600, 150, 200])
        .with_precision_and_scale(20, 2)
        .unwrap();
    let batch = RecordBatch::try_from_iter([
        (
            "signed",
            Arc::new(Int64Array::from(vec![
                999_999_999_999_999,
                -1_000_000_000_000_000,
                i64::MIN,
            ])) as ArrayRef,
        ),
        (
            "unsigned",
            Arc::new(UInt64Array::from(vec![u64::MAX, 1, 2])),
        ),
        ("whole", Arc::new(whole)),
    ])
    .unwrap();
    let file = std::fs::File::create(&input).unwrap();
    let mut writer = ArrowWriter::try_new(file, batch.schema(), None).unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();
    let columns = ["signed", "unsigned", "whole"].map(String::from).to_vec();
    let splits = columns
        .iter()
        .cloned()
        .map(TableSplit::Column)
        .chain([TableSplit::Rows(NonZeroU32::MIN)]);
    for split in splits {
        let report = verified(&input, split);
        assert_eq!(stored_as_text(&report), [(columns.clone(), Some(4))]);
    }
}

#[test]
fn a_column_of_codes_passes_the_value_check_on_every_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.csv");
    std::fs::write(&input, "code,n\n1E5,1\n200,2\n1E5,3\n").unwrap();
    for split in [
        TableSplit::Column("code".into()),
        TableSplit::Rows(NonZeroU32::MIN),
    ] {
        let report = verified(&input, split);
        assert_eq!(
            stored_as_text(&report),
            [(vec!["code".to_string()], Some(3))]
        );
    }
}

#[test]
fn every_kind_of_cell_passes_the_value_check() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.csv");
    std::fs::write(&input, MESSY).unwrap();
    verified(&input, TableSplit::Rows(NonZeroU32::new(2).unwrap()));
    for column in ["n", "f", "b", "d", "t", "text"] {
        verified(&input, TableSplit::Column(column.to_string()));
    }
}

#[test]
fn decimals_dates_and_late_instants_pass_the_value_check() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.parquet");
    let decimals = Decimal128Array::from(vec![Some(150), None, Some(-12_345_678_901_234_567)])
        .with_precision_and_scale(20, 2)
        .unwrap();
    let batch = RecordBatch::try_from_iter([
        ("price", Arc::new(decimals) as ArrayRef),
        (
            "day",
            Arc::new(Date32Array::from(vec![-25_567, 0, 2_932_896])),
        ),
        (
            "at",
            Arc::new(TimestampMicrosecondArray::from(vec![
                -1,
                1_500,
                253_402_300_799_999_999,
            ])),
        ),
        (
            "digits",
            Arc::new(StringArray::from(vec!["007", "1.50", ""])),
        ),
    ])
    .unwrap();
    let file = std::fs::File::create(&input).unwrap();
    let mut writer = ArrowWriter::try_new(file, batch.schema(), None).unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();
    for column in ["price", "day", "at", "digits"] {
        verified(&input, TableSplit::Column(column.to_string()));
    }
}

fn count_check(sheets: &[&[&[&str]]]) -> Option<&'static str> {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.csv");
    let output = dir.path().join("out.xlsx");
    std::fs::write(&input, "id,city\n1,Paris\n2,Aleppo\n3,Rome\n").unwrap();
    let mut workbook = Workbook::new();
    for rows in sheets {
        let sheet = workbook.add_worksheet();
        for (at, row) in rows.iter().enumerate() {
            sheet.write_row(at as u32, 0, row.iter().copied()).unwrap();
        }
    }
    workbook.save(&output).unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Xlsx,
        split: Some(TableSplit::Rows(NonZeroU32::new(2).unwrap())),
        ..Default::default()
    };
    check_published(&input, &output, InputFormat::Csv, &options, 3)
        .err()
        .map(|error| error.kind())
}

#[test]
fn the_count_check_reads_every_sheet() {
    let first: &[&[&str]] = &[&["id", "city"], &["1", "Paris"], &["2", "Aleppo"]];
    let second: &[&[&str]] = &[&["id", "city"], &["3", "Rome"]];
    assert_eq!(count_check(&[first, second]), None);
    assert_eq!(count_check(&[first]), Some("verify-mismatch"));
    assert_eq!(count_check(&[first, &second[..1]]), Some("verify-mismatch"));
    assert_eq!(
        count_check(&[first, &[&["id"], &["3"]]]),
        Some("verify-mismatch")
    );
    assert_eq!(
        count_check(&[first, second, &[]]),
        Some("verify-read-failed")
    );
}

#[test]
fn cancelling_as_the_split_value_check_starts_stops_in_that_check() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.csv");
    std::fs::write(&input, "id\n").unwrap();
    let parquet = dir.path().join("empty.parquet");
    convert(
        &input,
        &parquet,
        &ConvertOptions {
            to: OutputFormat::Parquet,
            ..Default::default()
        },
        |_| {},
    )
    .unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Xlsx,
        split: Some(TableSplit::Rows(NonZeroU32::MIN)),
        verify_values: true,
        ..Default::default()
    };
    let cancellation = ConversionCancellation::new();
    let from_callback = cancellation.clone();
    let error = convert_with_cancellation(
        &parquet,
        &dir.path().join("out.xlsx"),
        &options,
        &cancellation,
        move |_| from_callback.cancel(),
    )
    .unwrap_err();
    assert!(
        matches!(
            error,
            IqlebError::Cancelled {
                stage: "verify",
                ..
            }
        ),
        "{error:?}"
    );
}
