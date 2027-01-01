use crate::common::dirs::names as entries;
use arrow::array::builder::{Decimal128Builder, Int64Builder, MapBuilder, StringBuilder};
use arrow::array::{Array, ArrayRef, Int64Array, MapArray, RecordBatch, StringArray, StructArray};
use arrow::datatypes::{Field, Schema};
use arrow::ipc::reader::FileReader;
use arrow::ipc::writer::FileWriter;
use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use parquet::arrow::ArrowWriter;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const FIRST: i64 = 111;
const SECOND: i64 = 222;
const PARQUET_BATCH_ROWS: usize = 8192;
const OLD_DESTINATION: &[u8] = b"previous conversion output";
const TEXT_OUTPUTS: [OutputFormat; 6] = [
    OutputFormat::Json,
    OutputFormat::Jsonl,
    OutputFormat::Csv,
    OutputFormat::Tsv,
    OutputFormat::Psv,
    OutputFormat::Xlsx,
];

#[derive(Clone, Copy)]
enum Binary {
    Arrow,
    Parquet,
}

const BOTH: [Binary; 2] = [Binary::Arrow, Binary::Parquet];

impl Binary {
    fn extension(self) -> &'static str {
        match self {
            Binary::Arrow => "arrow",
            Binary::Parquet => "parquet",
        }
    }

    fn write(self, path: &Path, batches: &[RecordBatch]) {
        let file = std::fs::File::create(path).expect("create binary fixture");
        match self {
            Binary::Arrow => {
                let mut writer = FileWriter::try_new(file, batches[0].schema_ref())
                    .expect("create Arrow writer");
                for batch in batches {
                    writer.write(batch).expect("write Arrow batch");
                }
                writer.finish().expect("finish Arrow fixture");
            }
            Binary::Parquet => {
                let mut writer = ArrowWriter::try_new(file, batches[0].schema(), None)
                    .expect("create Parquet writer");
                for batch in batches {
                    writer.write(batch).expect("write Parquet batch");
                }
                writer.close().expect("finish Parquet fixture");
            }
        }
    }

    fn read_first_batch(self, path: &Path) -> RecordBatch {
        let file = std::fs::File::open(path).expect("open binary output");
        match self {
            Binary::Arrow => FileReader::try_new(file, None)
                .expect("open Arrow output")
                .next()
                .expect("one Arrow batch")
                .expect("read Arrow batch"),
            Binary::Parquet => ParquetRecordBatchReaderBuilder::try_new(file)
                .expect("open Parquet output")
                .build()
                .expect("build Parquet reader")
                .next()
                .expect("one Parquet batch")
                .expect("read Parquet batch"),
        }
    }
}

fn map_array(rows: &[Vec<(&str, i64)>]) -> ArrayRef {
    let mut builder = MapBuilder::new(None, StringBuilder::new(), Int64Builder::new());
    for entries in rows {
        for (key, value) in entries {
            builder.keys().append_value(*key);
            builder.values().append_value(*value);
        }
        builder.append(true).expect("finish map row");
    }
    Arc::new(builder.finish())
}

fn one_column_batch(name: &str, array: ArrayRef) -> RecordBatch {
    let schema = Arc::new(Schema::new(vec![Field::new(
        name,
        array.data_type().clone(),
        true,
    )]));
    RecordBatch::try_new(schema, vec![array]).expect("build fixture batch")
}

fn map_batch(rows: &[Vec<(&str, i64)>]) -> RecordBatch {
    one_column_batch("m", map_array(rows))
}

fn nested_map_batch(entries: Vec<(&str, i64)>) -> RecordBatch {
    let map = map_array(&[entries]);
    let nested: ArrayRef = Arc::new(StructArray::from(vec![(
        Arc::new(Field::new("labels", map.data_type().clone(), true)),
        map,
    )]));
    one_column_batch("metadata", nested)
}

fn repeated_values(first: i64, second: i64) -> RecordBatch {
    map_batch(&[vec![("a", first), ("a", second)]])
}

fn decimal_map_batch(entries: &[(&str, i128)]) -> RecordBatch {
    let values = Decimal128Builder::new()
        .with_precision_and_scale(10, 2)
        .expect("decimal fixture type");
    let mut builder = MapBuilder::new(None, StringBuilder::new(), values);
    for (key, value) in entries {
        builder.keys().append_value(*key);
        builder.values().append_value(*value);
    }
    builder.append(true).expect("finish decimal map row");
    one_column_batch("m", Arc::new(builder.finish()))
}

fn repeated_decimal_values() -> RecordBatch {
    decimal_map_batch(&[("a", 111), ("a", 222)])
}

fn fixture(dir: &Path, kind: Binary, batches: &[RecordBatch]) -> PathBuf {
    let path = dir.join(format!("input.{}", kind.extension()));
    kind.write(&path, batches);
    path
}

fn refusal(kind: Binary, batches: &[RecordBatch], to: OutputFormat) -> IqlebError {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture(dir.path(), kind, batches);
    let output = dir.path().join(format!("out.{}", to.extension()));
    std::fs::write(&output, OLD_DESTINATION).expect("seed existing destination");
    let options = ConvertOptions {
        to,
        ..Default::default()
    };

    let error = match convert(&input, &output, &options, |_| {}) {
        Err(error) => error,
        Ok(_) => panic!(
            "the repeated map key was silently accepted and replaced the destination for {to}"
        ),
    };
    assert_eq!(
        std::fs::read(&output).expect("read existing destination"),
        OLD_DESTINATION,
        "{to}: refusal must preserve the existing destination"
    );
    assert_eq!(
        entries(dir.path()),
        vec![
            format!("input.{}", kind.extension()),
            format!("out.{}", to.extension()),
        ],
        "{to}: refusal must clean its staging file"
    );
    error
}

fn assert_collision(error: &IqlebError, column: &str, key: &str, entry: usize) {
    match error {
        IqlebError::MapKeyCollision {
            column: actual_column,
            key: actual_key,
            entry: actual_entry,
        } => {
            assert_eq!(actual_column, column);
            assert_eq!(actual_key, key);
            assert_eq!(*actual_entry, entry);
        }
        other => panic!("expected MapKeyCollision, got: {other}"),
    }
    assert_eq!(error.kind(), "map-key-collision");
    assert_eq!(
        error.fields(),
        vec![
            ("column", column.to_string()),
            ("key", key.to_string()),
            ("entry", entry.to_string()),
        ]
    );
    let message = error.to_string();
    assert!(message.contains(column), "missing column in {message}");
    assert!(message.contains(key), "missing key in {message}");
    assert!(
        message.contains(&entry.to_string()),
        "missing entry in {message}"
    );
    assert!(message.contains("cannot preserve every entry"), "{message}");
}

fn convert_to(input: &Path, to: OutputFormat, name: &str) -> PathBuf {
    let output = input.with_file_name(format!("{name}.{}", to.extension()));
    convert(
        input,
        &output,
        &ConvertOptions {
            to,
            ..Default::default()
        },
        |_| {},
    )
    .expect("conversion should succeed");
    output
}

fn json_rows(path: &Path) -> Vec<Value> {
    serde_json::from_str(&std::fs::read_to_string(path).expect("read JSON output"))
        .expect("parse JSON output")
}

fn single_flat_cell(path: &Path) -> Value {
    let text = std::fs::read_to_string(path).expect("read flat text output");
    let cell = text.lines().nth(1).expect("one data row").trim();
    let cell = cell
        .strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
        .unwrap_or(cell)
        .replace("\"\"", "\"");
    serde_json::from_str(&cell).expect("parse flattened JSON cell")
}

fn map_entries(batch: &RecordBatch) -> Vec<(String, i64)> {
    let map = batch
        .column(0)
        .as_any()
        .downcast_ref::<MapArray>()
        .expect("map column");
    let row = map.value(0);
    let keys = row
        .column(0)
        .as_any()
        .downcast_ref::<StringArray>()
        .expect("string map keys");
    let values = row
        .column(1)
        .as_any()
        .downcast_ref::<Int64Array>()
        .expect("integer map values");
    (0..row.len())
        .map(|index| (keys.value(index).to_string(), values.value(index)))
        .collect()
}

#[test]
fn repeated_arrow_map_keys_are_refused_before_every_text_projection_loses_data() {
    let batch = repeated_values(FIRST, SECOND);
    for to in TEXT_OUTPUTS {
        assert_collision(
            &refusal(Binary::Arrow, std::slice::from_ref(&batch), to),
            "m",
            "a",
            2,
        );
    }
}

#[test]
fn repeated_parquet_map_keys_are_refused_before_every_text_projection_loses_data() {
    let batch = repeated_values(FIRST, SECOND);
    for to in TEXT_OUTPUTS {
        assert_collision(
            &refusal(Binary::Parquet, std::slice::from_ref(&batch), to),
            "m",
            "a",
            2,
        );
    }
}

#[test]
fn repeated_keys_are_not_lost_by_nested_leaf_fallback() {
    let batch = repeated_decimal_values();
    for kind in BOTH {
        for to in TEXT_OUTPUTS {
            assert_collision(
                &refusal(kind, std::slice::from_ref(&batch), to),
                "m",
                "a",
                2,
            );
        }
    }
    for (from, to) in [
        (Binary::Arrow, OutputFormat::Parquet),
        (Binary::Parquet, OutputFormat::Arrow),
    ] {
        assert_collision(
            &refusal(from, std::slice::from_ref(&batch), to),
            "m",
            "a",
            2,
        );
    }
}

#[test]
fn repeated_keys_with_identical_values_are_still_refused() {
    let batch = repeated_values(FIRST, FIRST);
    for kind in BOTH {
        assert_collision(
            &refusal(kind, std::slice::from_ref(&batch), OutputFormat::Json),
            "m",
            "a",
            2,
        );
    }
}

#[test]
fn a_collision_in_a_later_row_is_still_refused() {
    let batch = map_batch(&[
        vec![("a", FIRST), ("b", SECOND)],
        vec![("a", FIRST), ("a", SECOND)],
    ]);
    for kind in BOTH {
        assert_collision(
            &refusal(kind, std::slice::from_ref(&batch), OutputFormat::Jsonl),
            "m",
            "a",
            2,
        );
    }
}

#[test]
fn a_collision_in_a_later_record_batch_is_still_refused() {
    let early_rows = (0..PARQUET_BATCH_ROWS)
        .map(|_| vec![("a", FIRST), ("b", SECOND)])
        .collect::<Vec<_>>();
    let first = map_batch(&early_rows);
    let second = repeated_values(FIRST, SECOND);
    let batches = [first, second];
    for kind in BOTH {
        assert_collision(&refusal(kind, &batches, OutputFormat::Xlsx), "m", "a", 2);
    }
}

#[test]
fn a_nested_map_collision_reports_the_full_column_path() {
    let batch = nested_map_batch(vec![("a", FIRST), ("a", SECOND)]);
    for kind in BOTH {
        for to in [OutputFormat::Json, OutputFormat::Csv] {
            assert_collision(
                &refusal(kind, std::slice::from_ref(&batch), to),
                "metadata.labels",
                "a",
                2,
            );
        }
    }
}

#[test]
fn inspection_refuses_the_same_lossy_rendering() {
    for kind in BOTH {
        let dir = tempfile::tempdir().unwrap();
        let input = fixture(dir.path(), kind, &[repeated_values(FIRST, SECOND)]);
        let error = iqleb_core::inspect(&input, None).expect_err("inspection must not hide loss");
        assert_collision(&error, "m", "a", 2);
    }
}

#[test]
fn unique_map_keys_keep_the_supported_object_and_flat_cell_outputs() {
    let batch = map_batch(&[vec![("a", FIRST), ("b", SECOND)]]);
    for kind in BOTH {
        let dir = tempfile::tempdir().unwrap();
        let input = fixture(dir.path(), kind, std::slice::from_ref(&batch));
        let json = convert_to(&input, OutputFormat::Json, "unique");
        assert_eq!(
            json_rows(&json),
            vec![json!({"m": {"a": FIRST, "b": SECOND}})]
        );

        let csv = convert_to(&input, OutputFormat::Csv, "unique-flat");
        assert_eq!(single_flat_cell(&csv), json!({"a": FIRST, "b": SECOND}));

        let inspected = iqleb_core::inspect(&input, None).expect("inspect unique map");
        let rendered: Value = serde_json::from_str(
            inspected.sample[0][0]
                .as_deref()
                .expect("rendered unique map sample"),
        )
        .expect("parse rendered map sample");
        assert_eq!(rendered, json!({"a": FIRST, "b": SECOND}));
    }
}

#[test]
fn unique_map_keys_keep_the_existing_nested_leaf_fallback() {
    let batch = decimal_map_batch(&[("a", 111), ("b", 222)]);
    for kind in BOTH {
        let dir = tempfile::tempdir().unwrap();
        let input = fixture(dir.path(), kind, std::slice::from_ref(&batch));
        let json = convert_to(&input, OutputFormat::Json, "unique-decimal");
        let rows = json_rows(&json);
        let rendered: Value = serde_json::from_str(
            rows[0]["m"]
                .as_str()
                .expect("decimal map fallback remains JSON text"),
        )
        .expect("parse decimal map fallback");
        assert_eq!(rendered, json!({"a": 1.11, "b": 2.22}));

        let csv = convert_to(&input, OutputFormat::Csv, "unique-decimal-flat");
        assert_eq!(single_flat_cell(&csv), rendered);
    }
}

#[test]
fn binary_cross_conversions_preserve_every_repeated_entry() {
    let batch = repeated_values(FIRST, SECOND);
    for (from, to) in [
        (Binary::Arrow, Binary::Parquet),
        (Binary::Parquet, Binary::Arrow),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let input = fixture(dir.path(), from, std::slice::from_ref(&batch));
        let output_format = match to {
            Binary::Arrow => OutputFormat::Arrow,
            Binary::Parquet => OutputFormat::Parquet,
        };
        let output = convert_to(&input, output_format, "binary-output");
        assert_eq!(
            map_entries(&to.read_first_batch(&output)),
            vec![("a".to_string(), FIRST), ("a".to_string(), SECOND)]
        );
    }
}
