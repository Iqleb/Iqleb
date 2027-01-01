use super::support::*;
use arrow::array::{Array, Decimal128Array, Decimal256Array, ListArray, Time32MillisecondArray};
use arrow::buffer::OffsetBuffer;
use arrow::datatypes::{i256, Field};
use iqleb_core::OutputFormat;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn decimal_and_time_parquet(dir: &Path) -> PathBuf {
    let path = dir.join("dec_time.parquet");
    write_parquet(
        &path,
        &batch(vec![
            (
                "amount",
                Arc::new(
                    Decimal128Array::from(vec![150, -1])
                        .with_precision_and_scale(20, 2)
                        .unwrap(),
                ),
            ),
            (
                "opens",
                Arc::new(Time32MillisecondArray::from(vec![32_400_000, 1])),
            ),
        ]),
    );
    path
}

#[test]
fn decimal_columns_written_to_xlsx_as_numbers_are_not_noted_as_text() {
    let dir = tempfile::tempdir().unwrap();
    let input = decimal_and_time_parquet(dir.path());

    let (report, _) = convert_report(&input, OutputFormat::Xlsx);
    assert_type_note(
        &report,
        "Changed column types: opens time32(ms) -> text",
        &["opens"],
    );

    let (report, _) = convert_report(&input, OutputFormat::Csv);
    assert_type_note(
        &report,
        "Changed column types: amount decimal128(20, 2) -> text; opens time32(ms) -> text",
        &["amount", "opens"],
    );
}

#[test]
fn a_decimal_only_input_converted_to_xlsx_adds_no_type_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("dec.arrow");
    write_arrow(
        &input,
        &batch(vec![
            (
                "amount",
                Arc::new(
                    Decimal128Array::from(vec![150, -1])
                        .with_precision_and_scale(20, 2)
                        .unwrap(),
                ),
            ),
            (
                "big",
                Arc::new(
                    Decimal256Array::from(vec![i256::from_i128(12_345), i256::from_i128(1)])
                        .with_precision_and_scale(40, 3)
                        .unwrap(),
                ),
            ),
        ]),
    );

    let (report, _) = convert_report(&input, OutputFormat::Xlsx);
    assert!(report.notes.is_empty(), "{:?}", report.notes);
    assert!(report.note_details.is_empty(), "{:?}", report.note_details);
}

#[test]
fn a_decimal_inside_a_nested_column_is_still_noted_for_xlsx() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("nested.arrow");
    let prices = Decimal128Array::from(vec![150, 225])
        .with_precision_and_scale(10, 2)
        .unwrap();
    let field = Arc::new(Field::new("item", prices.data_type().clone(), true));
    let list = ListArray::new(
        field,
        OffsetBuffer::from_lengths([2]),
        Arc::new(prices.clone()),
        None,
    );
    write_arrow(
        &input,
        &batch(vec![
            ("prices", Arc::new(list)),
            ("amount", Arc::new(prices.slice(0, 1))),
        ]),
    );

    let (report, _) = convert_report(&input, OutputFormat::Xlsx);
    assert_type_note(
        &report,
        "Changed column types: prices nested -> JSON text (decimal128(10, 2))",
        &["prices"],
    );
}
