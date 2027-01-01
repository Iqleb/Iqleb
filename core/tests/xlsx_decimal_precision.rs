use crate::common::arrow_fixtures::write_parquet;
use crate::common::options::options_for;
use arrow::array::{ArrayRef, Decimal128Array, Decimal256Array, RecordBatch};
use arrow::datatypes::{i256, Field, Schema};
use arrow::ipc::writer::FileWriter;
use iqleb_core::{convert, ConvertReport, NoteKind, OutputFormat};
use std::fs::File;
use std::path::Path;
use std::sync::Arc;

fn unscaled(text: &str) -> String {
    text.replace('.', "")
}

const ROWS: usize = 2;

fn dec128(precision: u8, scale: i8, values: &[Option<&str>]) -> ArrayRef {
    Arc::new(
        Decimal128Array::from(
            values
                .iter()
                .chain(std::iter::repeat(&None))
                .take(ROWS)
                .map(|value| value.map(|text| unscaled(text).parse::<i128>().unwrap()))
                .collect::<Vec<_>>(),
        )
        .with_precision_and_scale(precision, scale)
        .unwrap(),
    )
}

fn dec256(precision: u8, scale: i8, values: &[Option<&str>]) -> ArrayRef {
    Arc::new(
        Decimal256Array::from(
            values
                .iter()
                .chain(std::iter::repeat(&None))
                .take(ROWS)
                .map(|value| value.map(|text| i256::from_string(&unscaled(text)).unwrap()))
                .collect::<Vec<_>>(),
        )
        .with_precision_and_scale(precision, scale)
        .unwrap(),
    )
}

fn batch(columns: &[(&str, ArrayRef)]) -> RecordBatch {
    let fields: Vec<Field> = columns
        .iter()
        .map(|(name, array)| Field::new(*name, array.data_type().clone(), true))
        .collect();
    RecordBatch::try_new(
        Arc::new(Schema::new(fields)),
        columns.iter().map(|(_, array)| array.clone()).collect(),
    )
    .unwrap()
}

fn write_arrow(path: &Path, batches: &[RecordBatch]) {
    let mut writer =
        FileWriter::try_new(File::create(path).unwrap(), &batches[0].schema()).unwrap();
    for batch in batches {
        writer.write(batch).unwrap();
    }
    writer.finish().unwrap();
}

fn to_xlsx(input: &Path) -> ConvertReport {
    let options = options_for(OutputFormat::Xlsx);
    convert(input, &input.with_extension("xlsx"), &options, |_| {}).unwrap()
}

fn decimal_details(report: &ConvertReport) -> Vec<(Vec<String>, Option<u64>)> {
    report
        .note_details
        .iter()
        .filter(|d| d.kind == NoteKind::DecimalPrecision)
        .map(|d| (d.columns.clone(), d.count))
        .collect()
}

fn text_details(report: &ConvertReport) -> Vec<(Vec<String>, Option<u64>)> {
    report
        .note_details
        .iter()
        .filter(|d| d.kind == NoteKind::NumbersAsText)
        .map(|d| (d.columns.clone(), d.count))
        .collect()
}

fn rounded(columns: &[&str], count: u64) -> Vec<(Vec<String>, Option<u64>)> {
    vec![(columns.iter().map(|c| c.to_string()).collect(), Some(count))]
}

fn arrow_report(dir: &Path, batches: &[RecordBatch]) -> ConvertReport {
    let input = dir.join("in.arrow");
    write_arrow(&input, batches);
    to_xlsx(&input)
}

fn assert_unreported(report: &ConvertReport) {
    assert!(decimal_details(report).is_empty(), "{:?}", report.notes);
    assert!(report.notes.is_empty(), "{:?}", report.notes);
}

#[test]
fn the_issue_file_names_the_wide_decimals_and_not_the_exact_one() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("dec.parquet");
    write_parquet(
        &input,
        &batch(&[
            ("d_small", dec128(10, 2, &[Some("1.50"), Some("-99999.99")])),
            (
                "d_big",
                dec128(20, 2, &[Some("123456789012345678.90"), Some("1.00")]),
            ),
            (
                "d38",
                dec128(
                    38,
                    10,
                    &[Some("1234567890123456789012345678.1234567890"), None],
                ),
            ),
        ]),
    );
    let report = to_xlsx(&input);
    assert_eq!(decimal_details(&report), rounded(&["d_big", "d38"], 2));
    let note = report
        .notes
        .iter()
        .find(|note| note.starts_with("Rounded"))
        .unwrap();
    assert!(note.contains("'d_big' (1), 'd38' (1)"), "{note}");
    assert!(!note.contains("d_small"), "{note}");
}

#[test]
fn long_whole_decimal256_arrow_values_are_text() {
    let dir = tempfile::tempdir().unwrap();
    let wide = "1".repeat(60);
    let report = arrow_report(
        dir.path(),
        &[batch(&[
            ("w", dec256(76, 0, &[Some(&wide), Some("7"), None])),
            ("n", dec256(40, 2, &[Some("123456789012345.67")])),
        ])],
    );
    assert_eq!(text_details(&report), rounded(&["w"], 1));
    assert!(decimal_details(&report).is_empty(), "{:?}", report.notes);
}

#[test]
fn whole_decimals_of_extreme_precision_are_text() {
    let dir = tempfile::tempdir().unwrap();
    let nines = "9".repeat(38);
    let report = arrow_report(
        dir.path(),
        &[batch(&[
            ("d38", dec128(38, 0, &[Some(&nines), Some("-1")])),
            ("d76", dec256(76, 0, &[Some(&"9".repeat(76))])),
        ])],
    );
    assert_eq!(text_details(&report), rounded(&["d38", "d76"], 2));
}

#[test]
fn digit_boundaries_decide_whether_a_cell_is_rounded() {
    let dir = tempfile::tempdir().unwrap();
    let exact = arrow_report(
        dir.path(),
        &[batch(&[
            (
                "fifteen",
                dec128(15, 0, &[Some("999999999999999"), Some("-999999999999999")]),
            ),
            (
                "half",
                dec128(
                    17,
                    1,
                    &[Some("1234567890123456.5"), Some("-1234567890123456.5")],
                ),
            ),
            ("fraction", dec128(18, 18, &[Some("0.500000000000000000")])),
            ("zero", dec128(10, 2, &[Some("0.00"), Some("-0.00")])),
            ("money", dec128(10, 2, &[Some("1.50"), Some("-99999.99")])),
            ("moved", dec128(15, 10, &[Some("12345.6789012345")])),
        ])],
    );
    assert_unreported(&exact);

    let inexact = arrow_report(
        dir.path(),
        &[batch(&[
            ("sixteen", dec128(16, 0, &[Some("1234567890123456")])),
            ("past_2_53", dec128(16, 0, &[Some("9007199254740993")])),
            (
                "seventeen",
                dec128(
                    17,
                    0,
                    &[Some("12345678901234567"), Some("-12345678901234567")],
                ),
            ),
            ("moved", dec128(18, 18, &[Some("0.123456789012345678")])),
        ])],
    );
    assert_eq!(
        text_details(&inexact),
        rounded(&["sixteen", "past_2_53", "seventeen"], 4)
    );
    assert_eq!(decimal_details(&inexact), rounded(&["moved"], 1));
}

#[test]
fn a_negative_scale_is_judged_by_its_expanded_digits() {
    let dir = tempfile::tempdir().unwrap();
    let report = arrow_report(
        dir.path(),
        &[batch(&[
            ("exact", dec128(10, -3, &[Some("12345"), Some("0")])),
            ("wide", dec128(30, -5, &[Some("123456789012345678")])),
        ])],
    );
    assert_eq!(text_details(&report), rounded(&["wide"], 1));
}

#[test]
fn a_rounded_value_in_a_later_batch_is_counted_with_the_first() {
    let dir = tempfile::tempdir().unwrap();
    let report = arrow_report(
        dir.path(),
        &[
            batch(&[(
                "d",
                dec128(20, 2, &[Some("1.00"), Some("123456789012345678.90")]),
            )]),
            batch(&[("d", dec128(20, 2, &[Some("2.00")]))]),
            batch(&[("d", dec128(20, 2, &[Some("876543210987654321.09")]))]),
        ],
    );
    assert_eq!(decimal_details(&report), rounded(&["d"], 2));
}

#[test]
fn the_first_rounded_value_may_appear_in_the_last_batch() {
    let dir = tempfile::tempdir().unwrap();
    let report = arrow_report(
        dir.path(),
        &[
            batch(&[("d", dec128(20, 2, &[Some("1.00")]))]),
            batch(&[("d", dec128(20, 2, &[Some("123456789012345678.90")]))]),
        ],
    );
    assert_eq!(decimal_details(&report), rounded(&["d"], 1));
}

#[test]
fn parquet_decimal256_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.parquet");
    write_parquet(
        &input,
        &batch(&[(
            "d",
            dec256(50, 2, &[Some("123456789012345678901234567890.12")]),
        )]),
    );
    assert_eq!(decimal_details(&to_xlsx(&input)), rounded(&["d"], 1));
}

#[test]
fn orc_decimals_are_reported() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.orc");
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/orc-decimals/wide.orc"),
        &input,
    )
    .unwrap();
    assert_eq!(decimal_details(&to_xlsx(&input)), rounded(&["wide"], 1));
}

fn twos_complement(value: i128, size: usize) -> Vec<u8> {
    let bytes = value.to_be_bytes();
    let fill = if value < 0 { 0xff } else { 0x00 };
    let mut out = vec![fill; size.saturating_sub(bytes.len())];
    out.extend_from_slice(&bytes[bytes.len().saturating_sub(size)..]);
    out
}

fn avro_report(dir: &Path, wide_type: &str, narrow_type: &str, size: usize) -> ConvertReport {
    use apache_avro::types::Value;
    let schema = apache_avro::Schema::parse_str(&format!(
        r#"{{"type":"record","name":"R","fields":[
            {{"name":"wide","type":{wide_type}}},
            {{"name":"narrow","type":{narrow_type}}}
        ]}}"#
    ))
    .unwrap();
    let wrap =
        |value: i128| Value::Decimal(apache_avro::Decimal::from(twos_complement(value, size)));
    let input = dir.join("in.avro");
    let mut writer = apache_avro::Writer::new(&schema, File::create(&input).unwrap()).unwrap();
    for (wide, narrow) in [
        (12_345_678_901_234_567_890_i128, 150_i128),
        (100, -9_999_999),
    ] {
        writer
            .append_value(Value::Record(vec![
                ("wide".to_string(), wrap(wide)),
                ("narrow".to_string(), wrap(narrow)),
            ]))
            .unwrap();
    }
    writer.flush().unwrap();
    to_xlsx(&input)
}

#[test]
fn avro_bytes_decimals_are_reported() {
    let dir = tempfile::tempdir().unwrap();
    let report = avro_report(
        dir.path(),
        r#"{"type":"bytes","logicalType":"decimal","precision":24,"scale":2}"#,
        r#"{"type":"bytes","logicalType":"decimal","precision":24,"scale":2}"#,
        9,
    );
    assert_eq!(decimal_details(&report), rounded(&["wide"], 1));
}

#[test]
fn avro_fixed_decimals_are_reported() {
    let dir = tempfile::tempdir().unwrap();
    let report = avro_report(
        dir.path(),
        r#"{"type":"fixed","name":"Dec","size":16,"logicalType":"decimal","precision":24,"scale":2}"#,
        r#""Dec""#,
        16,
    );
    assert_eq!(decimal_details(&report), rounded(&["wide"], 1));
}

#[test]
fn a_decimal_inside_a_list_is_written_as_text_and_not_reported() {
    use arrow::array::builder::{Decimal128Builder, ListBuilder};
    let dir = tempfile::tempdir().unwrap();
    let mut builder = ListBuilder::new(
        Decimal128Builder::new()
            .with_precision_and_scale(20, 2)
            .unwrap(),
    );
    builder
        .values()
        .append_value(12_345_678_901_234_567_890_i128);
    builder.append(true);
    let report = arrow_report(dir.path(), &[batch(&[("l", Arc::new(builder.finish()))])]);
    assert!(decimal_details(&report).is_empty(), "{:?}", report.notes);
}
