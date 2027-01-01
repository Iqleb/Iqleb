use crate::common;
use crate::common::dirs::names as entries;
use crate::common::error_fields::assert_duplicate;

use arrow::array::{ArrayRef, Int64Array, RecordBatch, StructArray};
use arrow::datatypes::{DataType, Field, Schema};
use arrow::ipc::writer::FileWriter;
use common::convert_to;
use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat};
use orc_rust::ArrowWriterBuilder;
use parquet::arrow::ArrowWriter;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const FIRST: i64 = 111;
const SECOND: i64 = 222;
const OLD_DESTINATION: &[u8] = b"previous conversion output";

#[derive(Clone, Copy)]
enum Binary {
    Arrow,
    Parquet,
    Orc,
}

const BOTH: [Binary; 2] = [Binary::Arrow, Binary::Parquet];

impl Binary {
    fn extension(self) -> &'static str {
        match self {
            Binary::Arrow => "arrow",
            Binary::Parquet => "parquet",
            Binary::Orc => "orc",
        }
    }

    fn write(self, path: &Path, batch: &RecordBatch) {
        let file = std::fs::File::create(path).expect("create binary fixture");
        match self {
            Binary::Arrow => {
                let mut writer =
                    FileWriter::try_new(file, batch.schema_ref()).expect("arrow ipc writer");
                writer.write(batch).expect("write arrow batch");
                writer.finish().expect("finish arrow fixture");
            }
            Binary::Parquet => {
                let mut writer =
                    ArrowWriter::try_new(file, batch.schema(), None).expect("parquet writer");
                writer.write(batch).expect("write parquet batch");
                writer.close().expect("close parquet fixture");
            }
            Binary::Orc => {
                let mut writer = ArrowWriterBuilder::new(file, batch.schema())
                    .try_build()
                    .expect("orc writer");
                writer.write(batch).expect("write orc batch");
                writer.close().expect("close orc fixture");
            }
        }
    }
}

fn ints(value: i64) -> ArrayRef {
    Arc::new(Int64Array::from(vec![value]))
}

fn struct_of(children: &[(&str, i64)]) -> ArrayRef {
    Arc::new(StructArray::from(
        children
            .iter()
            .map(|(name, value)| {
                (
                    Arc::new(Field::new(*name, DataType::Int64, true)),
                    ints(*value),
                )
            })
            .collect::<Vec<_>>(),
    ))
}

fn batch(columns: Vec<(&str, ArrayRef)>) -> RecordBatch {
    let schema = Arc::new(Schema::new(
        columns
            .iter()
            .map(|(name, array)| Field::new(*name, array.data_type().clone(), true))
            .collect::<Vec<_>>(),
    ));
    let arrays = columns.into_iter().map(|(_, array)| array).collect();
    RecordBatch::try_new(schema, arrays).expect("fixture batch")
}

fn duplicate_top_level() -> RecordBatch {
    batch(vec![("same", ints(FIRST)), ("same", ints(SECOND))])
}

fn duplicate_struct_children() -> RecordBatch {
    batch(vec![("s", struct_of(&[("same", FIRST), ("same", SECOND)]))])
}

fn same_child_in_two_structs() -> RecordBatch {
    batch(vec![
        ("a", struct_of(&[("same", FIRST)])),
        ("b", struct_of(&[("same", SECOND)])),
    ])
}

fn distinct_top_level() -> RecordBatch {
    batch(vec![("x", ints(FIRST)), ("y", ints(SECOND))])
}

fn distinct_struct_children() -> RecordBatch {
    batch(vec![(
        "s",
        struct_of(&[("first", FIRST), ("second", SECOND)]),
    )])
}

fn fixture(dir: &Path, kind: Binary, batch: &RecordBatch) -> PathBuf {
    let path = dir.join(format!("input.{}", kind.extension()));
    kind.write(&path, batch);
    path
}

fn json_rows(path: &Path) -> Vec<Value> {
    let text = std::fs::read_to_string(path).expect("read json output");
    serde_json::from_str(&text).expect("parse json output")
}

fn single_csv_cell(path: &Path) -> Value {
    let text = std::fs::read_to_string(path).expect("read csv output");
    let cell = text.lines().nth(1).expect("csv data row").trim();
    let cell = cell
        .strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
        .unwrap_or(cell)
        .replace("\"\"", "\"");
    serde_json::from_str(&cell).expect("parse the flattened cell")
}

fn refusal(kind: Binary, batch: &RecordBatch, to: OutputFormat) -> IqlebError {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture(dir.path(), kind, batch);
    let output = dir.path().join(format!("out.{}", to.extension()));
    std::fs::write(&output, OLD_DESTINATION).expect("seed the destination");

    let options = ConvertOptions {
        to,
        ..Default::default()
    };
    let error = match convert(&input, &output, &options, |_| {}) {
        Err(error) => error,
        Ok(_) => panic!(
            "{to}: expected a duplicate-field refusal, but the conversion succeeded and \
             replaced the destination with {:?}",
            std::fs::read_to_string(&output).unwrap_or_else(|_| "<unreadable>".to_string())
        ),
    };
    assert_eq!(
        std::fs::read(&output).expect("read destination"),
        OLD_DESTINATION,
        "{to}: a refusal must leave the existing destination untouched"
    );
    assert_eq!(
        entries(dir.path()),
        vec![
            format!("input.{}", kind.extension()),
            format!("out.{}", to.extension()),
        ],
        "{to}: a refusal must not leave staging behind"
    );
    error
}

#[test]
fn duplicate_top_level_names_are_refused_for_every_output() {
    for kind in [Binary::Arrow, Binary::Parquet, Binary::Orc] {
        for to in [
            OutputFormat::Json,
            OutputFormat::Jsonl,
            OutputFormat::Csv,
            OutputFormat::Parquet,
        ] {
            assert_duplicate(&refusal(kind, &duplicate_top_level(), to), "same");
        }
    }
}

#[test]
fn a_binary_schema_refusal_names_the_schema_instead_of_a_header_row() {
    for (kind, label) in [
        (Binary::Arrow, "Arrow IPC (Feather)"),
        (Binary::Parquet, "Parquet"),
        (Binary::Orc, "ORC"),
    ] {
        let message = refusal(kind, &duplicate_top_level(), OutputFormat::Csv).to_string();
        assert_eq!(
            message,
            format!(
                "Column 'same' appears twice in the {label} schema — Iqleb needs unique column names, so rename one in the program that wrote the file."
            )
        );
    }
}

#[test]
fn duplicate_struct_children_are_refused_for_json_jsonl_and_a_flattened_csv_cell() {
    for kind in BOTH {
        for to in [OutputFormat::Json, OutputFormat::Jsonl, OutputFormat::Csv] {
            assert_duplicate(&refusal(kind, &duplicate_struct_children(), to), "s.same");
        }
    }
}

#[test]
fn a_refused_schema_creates_no_output_file_at_all() {
    for kind in BOTH {
        let dir = tempfile::tempdir().unwrap();
        let input = fixture(dir.path(), kind, &duplicate_top_level());
        let output = dir.path().join("out.json");
        let options = ConvertOptions {
            to: OutputFormat::Json,
            ..Default::default()
        };

        assert!(
            convert(&input, &output, &options, |_| {}).is_err(),
            "an ambiguous schema must not convert"
        );
        assert!(
            !output.exists(),
            "the refusal must come before the output file is created"
        );
        assert_eq!(
            entries(dir.path()),
            vec![format!("input.{}", kind.extension())]
        );
    }
}

#[test]
fn inspecting_an_ambiguous_schema_reports_the_duplicate() {
    for kind in BOTH {
        let dir = tempfile::tempdir().unwrap();
        let top_level = fixture(dir.path(), kind, &duplicate_top_level());
        assert_duplicate(&iqleb_core::inspect(&top_level, None).unwrap_err(), "same");

        let nested = fixture(dir.path(), kind, &duplicate_struct_children());
        assert_duplicate(&iqleb_core::inspect(&nested, None).unwrap_err(), "s.same");
    }
}

#[test]
fn the_same_child_name_in_different_structs_keeps_every_value() {
    for kind in BOTH {
        let dir = tempfile::tempdir().unwrap();
        let input = fixture(dir.path(), kind, &same_child_in_two_structs());
        let json = convert_to(&input, OutputFormat::Json);
        assert_eq!(
            json_rows(&json),
            vec![json!({"a": {"same": FIRST}, "b": {"same": SECOND}})],
            "identical child names under different parents are not ambiguous"
        );
    }
}

#[test]
fn distinct_field_names_keep_every_value() {
    for kind in BOTH {
        let dir = tempfile::tempdir().unwrap();
        let input = fixture(dir.path(), kind, &distinct_top_level());
        let json = convert_to(&input, OutputFormat::Json);
        let rows = json_rows(&json);
        assert_eq!(rows, vec![json!({"x": FIRST, "y": SECOND})]);
        assert_eq!(
            rows[0].as_object().expect("a JSON object row").len(),
            2,
            "both fields must survive as separate keys"
        );
    }
}

#[test]
fn distinct_struct_children_still_flatten_into_one_json_text_cell() {
    for kind in BOTH {
        let dir = tempfile::tempdir().unwrap();
        let input = fixture(dir.path(), kind, &distinct_struct_children());
        let csv = convert_to(&input, OutputFormat::Csv);
        assert_eq!(
            single_csv_cell(&csv),
            json!({"first": FIRST, "second": SECOND})
        );
    }
}
