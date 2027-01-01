use super::support::*;
use apache_avro::types::Value;
use apache_avro::{Days, Duration, Millis, Months, Schema, Writer};
use arrow::array::{
    Array, ArrayRef, Decimal128Array, DurationNanosecondArray, Float16Array, Float32Array,
    StructArray, Time64NanosecondArray, TimestampMicrosecondArray, TimestampNanosecondArray,
};
use arrow::datatypes::{ArrowPrimitiveType, Field, Float16Type};
use iqleb_core::{convert, ConvertOptions, IqlebError, NoteKind, OutputFormat};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn decimal() -> ArrayRef {
    Arc::new(
        Decimal128Array::from(vec![150])
            .with_precision_and_scale(18, 2)
            .unwrap(),
    )
}

fn nanoseconds() -> ArrayRef {
    Arc::new(TimestampNanosecondArray::from(vec![1_001]))
}

fn both_in_one_column() -> ArrayRef {
    let member = |name: &str, values: ArrayRef| {
        let field = Arc::new(Field::new(name, values.data_type().clone(), true));
        (field, values)
    };
    Arc::new(StructArray::from(vec![
        member("ratio", Arc::new(Float32Array::from(vec![0.5]))),
        member("at", nanoseconds()),
    ]))
}

fn parquet(dir: &Path, name: &str, columns: Vec<(&str, ArrayRef)>) -> PathBuf {
    let path = dir.join(name).with_extension("parquet");
    write_parquet(&path, &batch(columns));
    path
}

fn refused_kinds(input: &Path, to: OutputFormat) -> String {
    let options = ConvertOptions {
        to,
        fail_on_loss: true,
        ..Default::default()
    };
    let output = input.with_extension("strict");
    match convert(input, &output, &options, |_| {}) {
        Err(IqlebError::FidelityLoss { kinds, .. }) => {
            assert!(!output.exists());
            kinds
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn each_change_has_the_kind_of_its_class_and_fail_on_loss_refuses_both() {
    let dir = tempfile::tempdir().unwrap();
    let zoned = TimestampMicrosecondArray::from(vec![0]).with_timezone("UTC");
    for (name, column, kind) in [
        ("decimal", decimal(), "typeNormalized"),
        (
            "float",
            Arc::new(Float32Array::from(vec![0.5])),
            "typeNormalized",
        ),
        ("zone", Arc::new(zoned), "valueDetailLost"),
        ("nanos", nanoseconds(), "valueDetailLost"),
    ] {
        let input = parquet(dir.path(), name, vec![("c", column)]);
        assert_eq!(refused_kinds(&input, OutputFormat::Csv), kind, "{name}");
    }
}

#[test]
fn a_file_with_both_classes_of_column_reports_both() {
    let dir = tempfile::tempdir().unwrap();
    let columns = vec![("at", nanoseconds()), ("amount", decimal())];
    let input = parquet(dir.path(), "both", columns);
    let kinds = refused_kinds(&input, OutputFormat::Csv);
    assert_eq!(kinds, "typeNormalized, valueDetailLost");
}

#[test]
fn a_column_with_both_classes_of_change_is_in_both_notes() {
    let dir = tempfile::tempdir().unwrap();
    let input = parquet(dir.path(), "nested", vec![("r", both_in_one_column())]);
    let (report, _) = convert_report(&input, OutputFormat::Parquet);
    assert_notes(
        &report,
        &[
            (
                NoteKind::TypeNormalized,
                "Changed column types: r nested leaves float32 -> float64",
                &["r"],
            ),
            (
                NoteKind::ValueDetailLost,
                "Lost detail in columns: r nested leaves ns -> us (truncated)",
                &["r"],
            ),
        ],
    );
}

#[test]
fn xlsx_leaves_out_the_decimal_and_keeps_the_lost_detail() {
    let dir = tempfile::tempdir().unwrap();
    let columns = vec![("amount", decimal()), ("at", nanoseconds())];
    let input = parquet(dir.path(), "xlsx", columns);
    let kinds = refused_kinds(&input, OutputFormat::Xlsx);
    assert!(kinds.contains("valueDetailLost"), "{kinds}");
    assert!(!kinds.contains("typeNormalized"), "{kinds}");
}

#[test]
fn a_change_called_type_only_keeps_every_nanosecond() {
    let dir = tempfile::tempdir().unwrap();
    let zoned = TimestampNanosecondArray::from(vec![1_001]).with_timezone("UTC");
    let nested = StructArray::from(vec![
        (
            Arc::new(Field::new("at", zoned.data_type().clone(), true)),
            Arc::new(zoned) as ArrayRef,
        ),
        (
            Arc::new(Field::new("price", decimal().data_type().clone(), true)),
            decimal(),
        ),
    ]);
    let input = dir.path().join("kept.arrow");
    write_arrow(
        &input,
        &batch(vec![
            ("time", Arc::new(Time64NanosecondArray::from(vec![1_001]))),
            ("span", Arc::new(DurationNanosecondArray::from(vec![1_001]))),
            ("nested", Arc::new(nested)),
        ]),
    );
    let (report, output) = convert_report(&input, OutputFormat::Csv);
    let kinds: Vec<NoteKind> = report.note_details.iter().map(|d| d.kind).collect();
    assert_eq!(kinds, [NoteKind::TypeNormalized]);
    let csv = std::fs::read_to_string(output).unwrap();
    assert_eq!(csv.matches("00.000001001").count(), 2, "{csv}");
    assert!(csv.contains("PT0.000001001S"), "{csv}");
}

#[test]
fn half_floats_change_type_and_zoned_nanoseconds_lose_detail() {
    let dir = tempfile::tempdir().unwrap();
    let half = <Float16Type as ArrowPrimitiveType>::Native::ONE;
    let zoned = TimestampNanosecondArray::from(vec![1_001]).with_timezone("UTC");
    let input = dir.path().join("typed.arrow");
    write_arrow(
        &input,
        &batch(vec![
            ("half", Arc::new(Float16Array::from(vec![half]))),
            ("at", Arc::new(zoned)),
        ]),
    );
    let (report, _) = convert_report(&input, OutputFormat::Csv);
    assert_notes(
        &report,
        &[
            (
                NoteKind::TypeNormalized,
                "Changed column types: half float16 -> float64",
                &["half"],
            ),
            (
                NoteKind::ValueDetailLost,
                "Lost detail in columns: at timestamp(ns) tz=UTC -> naive us (UTC instants, truncated)",
                &["at"],
            ),
        ],
    );
}

#[test]
fn avro_durations_change_type_and_microsecond_instants_lose_their_zone() {
    let dir = tempfile::tempdir().unwrap();
    let schema = Schema::parse_str(
        r#"{"type":"record","name":"Row","fields":[
            {"name":"at","type":{"type":"long","logicalType":"timestamp-micros"}},
            {"name":"span","type":{"type":"fixed","name":"D","size":12,"logicalType":"duration"}}
        ]}"#,
    )
    .unwrap();
    let input = dir.path().join("typed.avro");
    let file = std::fs::File::create(&input).unwrap();
    let mut writer = Writer::new(&schema, file).unwrap();
    let span = Duration::new(Months::new(1), Days::new(2), Millis::new(3));
    writer
        .append_value_ref(&Value::Record(vec![
            ("at".into(), Value::TimestampMicros(1)),
            ("span".into(), Value::Duration(span)),
        ]))
        .unwrap();
    writer.flush().unwrap();
    let (report, _) = convert_report(&input, OutputFormat::Csv);
    assert_notes(
        &report,
        &[
            (
                NoteKind::TypeNormalized,
                "Changed column types: span duration -> ISO 8601 text",
                &["span"],
            ),
            (
                NoteKind::ValueDetailLost,
                "Lost detail in columns: at timestamp-micros -> naive (UTC instants)",
                &["at"],
            ),
        ],
    );
}
