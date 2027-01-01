use crate::common;
use crate::common::ipc_file::ipc_file;
use arrow::array::{
    Array, ArrayRef, Decimal128Array, Decimal32Array, Decimal64Array, ListArray, RecordBatch,
    StructArray,
};
use arrow::buffer::OffsetBuffer;
use arrow::datatypes::{Field, Schema};
use calamine::{open_workbook_auto, Data, Reader};
use common::{convert_to, inspect};
use iqleb_core::{convert, ConvertOptions, OutputFormat};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/arrow-narrow-decimals")
        .join(name)
}

fn decimal32(values: &[Option<i32>], precision: u8, scale: i8) -> ArrayRef {
    Arc::new(
        Decimal32Array::from(values.to_vec())
            .with_precision_and_scale(precision, scale)
            .unwrap(),
    )
}

fn decimal64(values: &[Option<i64>], precision: u8, scale: i8) -> ArrayRef {
    Arc::new(
        Decimal64Array::from(values.to_vec())
            .with_precision_and_scale(precision, scale)
            .unwrap(),
    )
}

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
    let path = dir.join("narrow.arrow");
    std::fs::write(&path, ipc_file(&batch)).unwrap();
    path
}

fn lines(path: &Path) -> Vec<String> {
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect()
}

fn csv_of(columns: Vec<(&str, ArrayRef)>) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let source = write_ipc(dir.path(), columns);
    lines(&convert_to(&source, OutputFormat::Csv))
}

#[test]
fn the_issue_file_converts_to_exact_text_in_csv() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("dec3264.arrow");
    std::fs::copy(fixture("dec3264.arrow"), &source).unwrap();
    assert_eq!(
        lines(&convert_to(&source, OutputFormat::Csv)),
        ["d32,d64", "1.25,1234567.89", ",0.01", "-9.99,"]
    );
}

#[test]
fn the_issue_file_converts_to_jsonl_parquet_and_xlsx() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("dec3264.arrow");
    std::fs::copy(fixture("dec3264.arrow"), &source).unwrap();
    assert_eq!(
        lines(&convert_to(&source, OutputFormat::Jsonl)),
        [
            r#"{"d32":"1.25","d64":"1234567.89"}"#,
            r#"{"d32":null,"d64":"0.01"}"#,
            r#"{"d32":"-9.99","d64":null}"#
        ]
    );
    let parquet = convert_to(&source, OutputFormat::Parquet);
    assert_eq!(
        lines(&convert_to(&parquet, OutputFormat::Csv)),
        ["d32,d64", "1.25,1234567.89", ",0.01", "-9.99,"]
    );
    let xlsx = convert_to(&source, OutputFormat::Xlsx);
    let mut workbook = open_workbook_auto(&xlsx).unwrap();
    let sheet = workbook.worksheet_range_at(0).unwrap().unwrap();
    let rows: Vec<Vec<Data>> = sheet.rows().skip(1).map(<[Data]>::to_vec).collect();
    assert_eq!(rows[0], [Data::Float(1.25), Data::Float(1234567.89)]);
    assert_eq!(rows[1], [Data::Empty, Data::Float(0.01)]);
    assert_eq!(rows[2], [Data::Float(-9.99), Data::Empty]);
}

#[test]
fn the_issue_file_inspects_and_reports_the_decimal_type_names() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("dec3264.arrow");
    std::fs::copy(fixture("dec3264.arrow"), &source).unwrap();
    let info = inspect(&source);
    assert_eq!(info.columns[0].stats.min.as_deref(), Some("-9.99"));
    assert_eq!(info.columns[0].stats.max.as_deref(), Some("1.25"));
    assert_eq!(info.columns[1].stats.min.as_deref(), Some("0.01"));
    assert_eq!(info.columns[1].stats.max.as_deref(), Some("1234567.89"));
    let output = dir.path().join("out.csv");
    let report = convert(
        &source,
        &output,
        &ConvertOptions {
            to: OutputFormat::Csv,
            ..Default::default()
        },
        |_| {},
    )
    .unwrap();
    assert!(
        report.notes.iter().any(|note| note
            == "Changed column types: d32 decimal32(5, 2) -> text; d64 decimal64(12, 2) -> text"),
        "{:?}",
        report.notes
    );
}

#[test]
fn decimal32_at_precision_one_five_and_nine_keeps_every_digit() {
    assert_eq!(
        csv_of(vec![
            ("p1", decimal32(&[Some(9), Some(-9), Some(0), None], 1, 0)),
            (
                "p5",
                decimal32(&[Some(99_999), Some(-99_999), Some(0), None], 5, 2)
            ),
            (
                "p9",
                decimal32(
                    &[Some(999_999_999), Some(-999_999_999), Some(0), None],
                    9,
                    0
                )
            ),
        ]),
        [
            "p1,p5,p9",
            "9,999.99,999999999",
            "-9,-999.99,-999999999",
            "0,0.00,0",
            ",,"
        ]
    );
}

#[test]
fn decimal64_at_precision_ten_twelve_and_eighteen_keeps_every_digit() {
    assert_eq!(
        csv_of(vec![
            (
                "p10",
                decimal64(
                    &[Some(9_999_999_999), Some(-9_999_999_999), Some(0), None],
                    10,
                    0
                )
            ),
            (
                "p12",
                decimal64(
                    &[Some(999_999_999_999), Some(-999_999_999_999), Some(1), None],
                    12,
                    4
                )
            ),
            (
                "p18",
                decimal64(
                    &[
                        Some(999_999_999_999_999_999),
                        Some(-999_999_999_999_999_999),
                        Some(0),
                        None
                    ],
                    18,
                    0
                )
            ),
        ]),
        [
            "p10,p12,p18",
            "9999999999,99999999.9999,999999999999999999",
            "-9999999999,-99999999.9999,-999999999999999999",
            "0,0.0001,0",
            ",,"
        ]
    );
}

#[test]
fn scale_equal_to_precision_and_scale_zero_render_like_decimal128() {
    let wide: ArrayRef = Arc::new(
        Decimal128Array::from(vec![Some(999_999_999_i128), Some(-5), None, Some(0)])
            .with_precision_and_scale(9, 9)
            .unwrap(),
    );
    let narrow = decimal32(&[Some(999_999_999), Some(-5), None, Some(0)], 9, 9);
    let rows = csv_of(vec![("v", narrow)]);
    assert_eq!(rows, csv_of(vec![("v", wide)]));
    assert_eq!(
        rows,
        ["v", "0.999999999", "-0.000000005", "\"\"", "0.000000000"]
    );
}

#[test]
fn scale_equal_to_precision_for_decimal64_keeps_eighteen_places() {
    assert_eq!(
        csv_of(vec![(
            "v",
            decimal64(&[Some(999_999_999_999_999_999), Some(-1), Some(0)], 18, 18)
        )]),
        [
            "v",
            "0.999999999999999999",
            "-0.000000000000000001",
            "0.000000000000000000"
        ]
    );
}

#[test]
fn a_negative_scale_pads_the_digits_like_decimal128() {
    assert_eq!(
        csv_of(vec![
            ("a", decimal32(&[Some(123), Some(-5), Some(0)], 3, -2)),
            ("b", decimal64(&[Some(123), Some(-5), Some(0)], 3, -2)),
        ]),
        ["a,b", "12300,12300", "-500,-500", "0,0"]
    );
}

#[test]
fn a_value_wider_than_the_declared_precision_keeps_every_digit() {
    assert_eq!(
        csv_of(vec![
            (
                "a",
                decimal32(&[Some(i32::MAX), Some(i32::MIN), Some(5)], 3, 2)
            ),
            (
                "b",
                decimal64(&[Some(i64::MAX), Some(i64::MIN), Some(5)], 3, 2)
            ),
        ]),
        [
            "a,b",
            "21474836.47,92233720368547758.07",
            "-21474836.48,-92233720368547758.08",
            "0.05,0.05"
        ]
    );
}

#[test]
fn an_all_null_narrow_decimal_column_converts_to_empty_cells() {
    assert_eq!(
        csv_of(vec![
            ("a", decimal32(&[None, None], 5, 2)),
            ("b", decimal64(&[None, None], 12, 2)),
        ]),
        ["a,b", ",", ","]
    );
}

fn xlsx_rows(columns: Vec<(&str, ArrayRef)>) -> Vec<Vec<Data>> {
    let dir = tempfile::tempdir().unwrap();
    let source = write_ipc(dir.path(), columns);
    let mut workbook = open_workbook_auto(convert_to(&source, OutputFormat::Xlsx)).unwrap();
    let sheet = workbook.worksheet_range_at(0).unwrap().unwrap();
    sheet.rows().skip(1).map(<[Data]>::to_vec).collect()
}

fn wide(values: &[Option<i128>], precision: u8) -> ArrayRef {
    Arc::new(
        Decimal128Array::from(values.to_vec())
            .with_precision_and_scale(precision, 2)
            .unwrap(),
    )
}

#[test]
fn narrow_decimals_are_numbers_in_xlsx() {
    let rows = xlsx_rows(vec![
        ("a", decimal32(&[Some(150), Some(-1), None], 5, 2)),
        ("b", decimal64(&[Some(150), Some(-1), None], 12, 2)),
    ]);
    let same_as_decimal128 = xlsx_rows(vec![
        ("a", wide(&[Some(150), Some(-1), None], 5)),
        ("b", wide(&[Some(150), Some(-1), None], 12)),
    ]);
    assert_eq!(rows[0], [Data::Float(1.5), Data::Float(1.5)]);
    assert_eq!(rows[1], [Data::Float(-0.01), Data::Float(-0.01)]);
    assert_eq!(rows, same_as_decimal128);
}

#[test]
fn narrow_decimals_round_trip_through_parquet_arrow_and_json() {
    let dir = tempfile::tempdir().unwrap();
    let source = write_ipc(
        dir.path(),
        vec![
            ("a", decimal32(&[Some(150), Some(-1), None], 5, 2)),
            ("b", decimal64(&[Some(150), Some(-1), None], 12, 2)),
        ],
    );
    let expected = ["a,b", "1.50,1.50", "-0.01,-0.01", ","];
    let parquet = convert_to(&source, OutputFormat::Parquet);
    assert_eq!(lines(&convert_to(&parquet, OutputFormat::Csv)), expected);
    let arrow = convert_to(&parquet, OutputFormat::Arrow);
    assert_eq!(lines(&convert_to(&arrow, OutputFormat::Csv)), expected);
    assert_eq!(
        lines(&convert_to(&source, OutputFormat::Json))
            .join("")
            .replace([' ', '\n'], ""),
        r#"[{"a":"1.50","b":"1.50"},{"a":"-0.01","b":"-0.01"},{"a":null,"b":null}]"#
    );
}

#[test]
fn inspect_reports_exact_extremes_for_narrow_decimals() {
    let dir = tempfile::tempdir().unwrap();
    let source = write_ipc(
        dir.path(),
        vec![
            (
                "a",
                decimal32(&[Some(1000), Some(900), Some(-2000), None], 9, 2),
            ),
            (
                "b",
                decimal64(&[Some(1_000_000_000), Some(900), Some(-5), None], 18, 2),
            ),
        ],
    );
    let columns = inspect(&source).columns;
    assert_eq!(columns[0].stats.min.as_deref(), Some("-20.00"));
    assert_eq!(columns[0].stats.max.as_deref(), Some("10.00"));
    assert_eq!(columns[1].stats.min.as_deref(), Some("-0.05"));
    assert_eq!(columns[1].stats.max.as_deref(), Some("10000000.00"));
}

#[test]
fn narrow_decimals_inside_a_list_and_a_struct_match_decimal128() {
    let dir = tempfile::tempdir().unwrap();
    let list_of = |values: ArrayRef| -> ArrayRef {
        Arc::new(ListArray::new(
            Arc::new(Field::new("item", values.data_type().clone(), true)),
            OffsetBuffer::from_lengths([2, 1]),
            values,
            None,
        ))
    };
    let struct_of = |values: ArrayRef| -> ArrayRef {
        Arc::new(StructArray::new(
            vec![Field::new("x", values.data_type().clone(), true)].into(),
            vec![values],
            None,
        ))
    };
    let narrow_list = write_ipc(
        dir.path(),
        vec![
            (
                "l",
                list_of(decimal32(&[Some(150), None, Some(-250)], 5, 2)),
            ),
            (
                "m",
                list_of(decimal64(&[Some(150), None, Some(-250)], 12, 2)),
            ),
            ("s", struct_of(decimal32(&[Some(125), None], 5, 2))),
            ("t", struct_of(decimal64(&[Some(125), None], 12, 2))),
        ],
    );
    let wide_dir = tempfile::tempdir().unwrap();
    let wide_list = write_ipc(
        wide_dir.path(),
        vec![
            ("l", list_of(wide(&[Some(150), None, Some(-250)], 5))),
            ("m", list_of(wide(&[Some(150), None, Some(-250)], 12))),
            ("s", struct_of(wide(&[Some(125), None], 5))),
            ("t", struct_of(wide(&[Some(125), None], 12))),
        ],
    );
    let narrow_rows = lines(&convert_to(&narrow_list, OutputFormat::Jsonl));
    assert_eq!(
        narrow_rows,
        lines(&convert_to(&wide_list, OutputFormat::Jsonl))
    );
    assert_eq!(
        narrow_rows[0],
        r#"{"l":"[1.50,null]","m":"[1.50,null]","s":"{\"x\":1.25}","t":"{\"x\":1.25}"}"#
    );
}

#[test]
fn pyarrow_edge_cases_in_all_positions_convert() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("edges.arrow");
    std::fs::copy(fixture("edges.arrow"), &source).unwrap();
    let rows = lines(&convert_to(&source, OutputFormat::Csv));
    assert_eq!(rows[0], "a,b,c,d,e,f,allnull,l,s,m,h");
    assert!(rows[1].starts_with(
        "9,999999999,0.999999999,9999999999,999999999999999999,0.999999999999999999,,"
    ));
    assert!(rows[2].starts_with(
        "-9,-999999999,-0.999999999,-9999999999,-999999999999999999,-0.999999999999999999,,"
    ));
    assert!(rows[3].starts_with("0,0,0.000000000,0,0,0.000000000000000000,,"));
    assert!(rows[4].starts_with(",,,,,,,"));
}

#[test]
fn the_column_type_of_a_narrow_decimal_is_a_string_in_inspect() {
    let dir = tempfile::tempdir().unwrap();
    let source = write_ipc(
        dir.path(),
        vec![
            ("a", decimal32(&[Some(1)], 5, 2)),
            ("b", decimal64(&[Some(1)], 12, 2)),
            (
                "c",
                Arc::new(
                    Decimal128Array::from(vec![1_i128])
                        .with_precision_and_scale(20, 2)
                        .unwrap(),
                ),
            ),
        ],
    );
    let columns = inspect(&source).columns;
    assert_eq!(columns[0].ui_type, columns[2].ui_type);
    assert_eq!(columns[1].ui_type, columns[2].ui_type);
    assert_eq!(columns[0].arrow_type, columns[2].arrow_type);
    assert_eq!(columns[1].arrow_type, columns[2].arrow_type);
}
