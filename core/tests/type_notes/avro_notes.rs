use super::support::*;
use crate::common;
use apache_avro::types::Value;
use apache_avro::{Schema, Writer};
use arrow::array::{Array, TimestampMicrosecondArray};
use arrow::datatypes::DataType;
use common::inspect;
use iqleb_core::{NoteKind, OutputFormat};
use std::fs::File;
use std::path::{Path, PathBuf};

fn avro_times(dir: &Path) -> PathBuf {
    let schema = Schema::parse_str(
        r#"{"type":"record","name":"Row","fields":[
            {"name":"utc","type":{"type":"long","logicalType":"timestamp-millis"}},
            {"name":"local","type":{"type":"long","logicalType":"local-timestamp-millis"}},
            {"name":"opens","type":{"type":"int","logicalType":"time-millis"}},
            {"name":"t","type":{"type":"long","logicalType":"timestamp-nanos"}},
            {"name":"ln","type":{"type":"long","logicalType":"local-timestamp-nanos"}},
            {"name":"d","type":{"type":"bytes","logicalType":"decimal","precision":10,"scale":2}}
        ]}"#,
    )
    .unwrap();
    let path = dir.join("times.avro");
    let mut writer = Writer::new(&schema, File::create(&path).unwrap()).unwrap();
    for nanos in [-1, -1_500_000_001] {
        writer
            .append_value_ref(&Value::Record(vec![
                ("utc".into(), Value::TimestampMillis(1_790_000_000_000)),
                (
                    "local".into(),
                    Value::LocalTimestampMillis(1_790_000_000_000),
                ),
                ("opens".into(), Value::TimeMillis(32_400_000)),
                ("t".into(), Value::TimestampNanos(nanos)),
                ("ln".into(), Value::LocalTimestampNanos(nanos)),
                (
                    "d".into(),
                    Value::Decimal(apache_avro::Decimal::from(vec![0x04, 0xd2])),
                ),
            ]))
            .unwrap();
    }
    writer.flush().unwrap();
    path
}

#[test]
fn avro_to_parquet_notes_instants_nanosecond_truncation_time_of_day_and_decimals() {
    let dir = tempfile::tempdir().unwrap();
    let input = avro_times(dir.path());

    let (report, output) = convert_report(&input, OutputFormat::Parquet);
    assert_notes(
        &report,
        &[
            (
                NoteKind::TypeNormalized,
                "Changed column types: opens time-millis -> text; d decimal(10, 2) -> text",
                &["opens", "d"],
            ),
            (
                NoteKind::ValueDetailLost,
                "Lost detail in columns: utc timestamp-millis -> naive (UTC instants); \
t timestamp-nanos -> naive us (UTC instants, truncated); \
ln local-timestamp-nanos ns -> us (truncated)",
                &["utc", "t", "ln"],
            ),
        ],
    );

    let out = parquet_output(&output);
    let micros = |column: &str| {
        out.column_by_name(column)
            .unwrap()
            .as_any()
            .downcast_ref::<TimestampMicrosecondArray>()
            .unwrap()
            .values()
            .to_vec()
    };
    assert_eq!(micros("t"), [0, -1_500_000]);
    assert_eq!(micros("ln"), [0, -1_500_000]);
    assert_eq!(type_of(&out, "opens"), DataType::Utf8);
}

#[test]
fn pre_1970_nanoseconds_keep_the_truncated_value_and_say_so() {
    let dir = tempfile::tempdir().unwrap();
    let input = typed_timestamps(dir.path());
    let (report, output) = convert_report(&input, OutputFormat::Csv);
    assert_eq!(report.notes.len(), 1);
    assert!(report.notes[0].contains("ts_ns ns -> us (truncated)"));
    let csv = std::fs::read_to_string(output).unwrap();
    assert!(
        csv.starts_with("ts_ns,ny\n1970-01-01T00:00:00,1970-01-01T00:00:00\n"),
        "{csv}"
    );
}

fn avro_floats(dir: &Path) -> PathBuf {
    let schema = Schema::parse_str(
        r#"{"type":"record","name":"Row","fields":[
            {"name":"f","type":"float"},
            {"name":"d","type":"double"},
            {"name":"u","type":["null","float"]},
            {"name":"a","type":{"type":"array","items":"float"}}
        ]}"#,
    )
    .unwrap();
    let path = dir.join("floats.avro");
    let mut writer = Writer::new(&schema, File::create(&path).unwrap()).unwrap();
    writer
        .append_value_ref(&Value::Record(vec![
            ("f".into(), Value::Float(0.1)),
            ("d".into(), Value::Double(0.1)),
            ("u".into(), Value::Union(1, Box::new(Value::Float(0.1)))),
            ("a".into(), Value::Array(vec![Value::Float(0.1)])),
        ]))
        .unwrap();
    writer.flush().unwrap();
    path
}

const AVRO_FLOAT_NOTE: &str = "Changed column types: f float32 -> float64; \
u float32 -> float64; a nested leaves float32 -> float64";

#[test]
fn avro_float_columns_note_the_float64_widening() {
    let dir = tempfile::tempdir().unwrap();
    let input = avro_floats(dir.path());

    let (report, output) = convert_report(&input, OutputFormat::Csv);
    assert_type_note(&report, AVRO_FLOAT_NOTE, &["f", "u", "a"]);
    let csv = std::fs::read_to_string(output).unwrap();
    assert!(
        csv.contains("0.10000000149011612,0.1,0.10000000149011612,[0.10000000149011612]"),
        "{csv}"
    );

    let info = inspect(&input);
    assert_eq!(info.notes, [AVRO_FLOAT_NOTE]);
    assert_eq!(info.note_details, report.note_details);
}

fn avro_nested_leaves(dir: &Path) -> PathBuf {
    let schema = Schema::parse_str(
        r#"{"type":"record","name":"Row","fields":[
            {"name":"l","type":{"type":"array","items":{"type":"bytes","logicalType":"decimal","precision":10,"scale":2}}},
            {"name":"m","type":{"type":"map","values":{"type":"int","logicalType":"time-millis"}}},
            {"name":"s","type":{"type":"record","name":"Inner","fields":[
                {"name":"t","type":{"type":"long","logicalType":"time-micros"}},
                {"name":"d","type":{"type":"bytes","logicalType":"decimal","precision":5,"scale":1}}
            ]}}
        ]}"#,
    )
    .unwrap();
    let path = dir.join("nested.avro");
    let mut writer = Writer::new(&schema, File::create(&path).unwrap()).unwrap();
    writer
        .append_value_ref(&Value::Record(vec![
            (
                "l".into(),
                Value::Array(vec![Value::Decimal(apache_avro::Decimal::from(vec![
                    0x00, 0x96,
                ]))]),
            ),
            (
                "m".into(),
                Value::Map([("k".to_string(), Value::TimeMillis(3_600_000))].into()),
            ),
            (
                "s".into(),
                Value::Record(vec![
                    ("t".into(), Value::TimeMicros(3_723_000_000)),
                    (
                        "d".into(),
                        Value::Decimal(apache_avro::Decimal::from(vec![0x19])),
                    ),
                ]),
            ),
        ]))
        .unwrap();
    writer.flush().unwrap();
    path
}

#[test]
fn avro_nested_decimal_and_time_leaves_stay_nested_with_text_leaves() {
    let dir = tempfile::tempdir().unwrap();
    let input = avro_nested_leaves(dir.path());

    let (report, output) = convert_report(&input, OutputFormat::Parquet);
    assert_type_note(
        &report,
        "Changed column types: l nested leaves decimal(10, 2) -> text; \
m nested leaves time-millis -> text; \
s nested leaves time-micros -> text, decimal(5, 1) -> text",
        &["l", "m", "s"],
    );

    let out = parquet_output(&output);
    let DataType::List(item) = type_of(&out, "l") else {
        panic!("l should stay a list");
    };
    assert_eq!(item.data_type(), &DataType::Utf8);
    let DataType::Map(entries, _) = type_of(&out, "m") else {
        panic!("m should stay a map");
    };
    let DataType::Struct(entry) = entries.data_type() else {
        panic!("map entries should be a struct");
    };
    assert_eq!(
        entry
            .iter()
            .map(|field| field.data_type().clone())
            .collect::<Vec<_>>(),
        [DataType::Utf8, DataType::Utf8]
    );
    let DataType::Struct(fields) = type_of(&out, "s") else {
        panic!("s should stay a struct");
    };
    assert_eq!(
        fields
            .iter()
            .map(|field| (field.name().as_str(), field.data_type().clone()))
            .collect::<Vec<_>>(),
        [("t", DataType::Utf8), ("d", DataType::Utf8)]
    );

    let (_, csv) = convert_report(&input, OutputFormat::Csv);
    assert_eq!(
        std::fs::read_to_string(csv).unwrap(),
        "l,m,s\n\"[\"\"1.50\"\"]\",\"{\"\"k\"\":\"\"01:00:00\"\"}\",\"{\"\"t\"\":\"\"01:02:03\"\",\"\"d\"\":\"\"2.5\"\"}\"\n"
    );
}

#[test]
fn avro_nested_decimals_stay_listed_for_xlsx() {
    let dir = tempfile::tempdir().unwrap();
    let input = avro_nested_leaves(dir.path());
    let (report, _) = convert_report(&input, OutputFormat::Xlsx);
    assert_eq!(report.note_details[0].kind, NoteKind::TypeNormalized);
    assert_eq!(report.note_details[0].columns, ["l", "m", "s"]);
}

fn avro_reused_types(dir: &Path) -> PathBuf {
    let schema = Schema::parse_str(
        r#"{"type":"record","name":"Row","fields":[
            {"name":"r","type":{"type":"record","name":"R","fields":[
                {"name":"a","type":{"type":"array","items":{"type":"fixed","name":"Dec","size":8,"logicalType":"decimal","precision":10,"scale":2}}},
                {"name":"b","type":"Dec"}
            ]}},
            {"name":"x","type":{"type":"map","values":"Dec"}},
            {"name":"p","type":{"type":"record","name":"P","fields":[
                {"name":"q","type":{"type":"record","name":"Pt","fields":[
                    {"name":"t","type":{"type":"int","logicalType":"time-millis"}}
                ]}},
                {"name":"u","type":"Pt"}
            ]}},
            {"name":"y","type":{"type":"array","items":"Pt"}}
        ]}"#,
    )
    .unwrap();
    let decimal = || Value::Decimal(apache_avro::Decimal::from(vec![0x00, 0x96]));
    let point = || Value::Record(vec![("t".into(), Value::TimeMillis(3_600_000))]);
    let path = dir.join("reused.avro");
    let mut writer = Writer::new(&schema, File::create(&path).unwrap()).unwrap();
    writer
        .append_value_ref(&Value::Record(vec![
            (
                "r".into(),
                Value::Record(vec![
                    ("a".into(), Value::Array(vec![decimal()])),
                    ("b".into(), decimal()),
                ]),
            ),
            (
                "x".into(),
                Value::Map([("k".to_string(), decimal())].into()),
            ),
            (
                "p".into(),
                Value::Record(vec![("q".into(), point()), ("u".into(), point())]),
            ),
            ("y".into(), Value::Array(vec![point()])),
        ]))
        .unwrap();
    writer.flush().unwrap();
    path
}

#[test]
fn avro_reused_named_types_are_converted_and_noted_once_per_column() {
    let dir = tempfile::tempdir().unwrap();
    let input = avro_reused_types(dir.path());

    let (report, output) = convert_report(&input, OutputFormat::Csv);
    assert_type_note(
        &report,
        "Changed column types: r nested leaves decimal(10, 2) -> text; \
x nested leaves decimal(10, 2) -> text; \
p nested leaves time-millis -> text; \
y nested leaves time-millis -> text",
        &["r", "x", "p", "y"],
    );
    assert_eq!(
        std::fs::read_to_string(output).unwrap(),
        "r,x,p,y\n\"{\"\"a\"\":[\"\"1.50\"\"],\"\"b\"\":\"\"1.50\"\"}\",\"{\"\"k\"\":\"\"1.50\"\"}\",\"{\"\"q\"\":{\"\"t\"\":\"\"01:00:00\"\"},\"\"u\"\":{\"\"t\"\":\"\"01:00:00\"\"}}\",\"[{\"\"t\"\":\"\"01:00:00\"\"}]\"\n"
    );
}
