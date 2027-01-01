use crate::common::dirs::names;
use crate::common::options::options_for;
use arrow::array::{
    ArrayRef, Date32Array, Int32Array, RecordBatch, StructArray, TimestampMicrosecondArray,
};
use arrow::datatypes::{DataType, Field, Schema, TimeUnit};
use arrow::ipc::reader::FileReader;
use arrow::ipc::writer::FileWriter;
use iqleb_core::{convert, IqlebError, OutputFormat};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use parquet::arrow::ArrowWriter;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(super) const OLD_DESTINATION: &[u8] = b"previous conversion output";

#[derive(Clone, Copy)]
pub(super) enum Binary {
    Arrow,
    Parquet,
}

impl Binary {
    pub(super) fn extension(self) -> &'static str {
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
                    .expect("create Arrow fixture writer");
                for batch in batches {
                    writer.write(batch).expect("write Arrow fixture batch");
                }
                writer.finish().expect("finish Arrow fixture");
            }
            Binary::Parquet => {
                let mut writer = ArrowWriter::try_new(file, batches[0].schema(), None)
                    .expect("create Parquet fixture writer");
                for batch in batches {
                    writer.write(batch).expect("write Parquet fixture batch");
                }
                writer.close().expect("finish Parquet fixture");
            }
        }
    }

    pub(super) fn read_batches(self, path: &Path) -> Vec<RecordBatch> {
        let file = std::fs::File::open(path).expect("open binary output");
        match self {
            Binary::Arrow => FileReader::try_new(file, None)
                .expect("open Arrow output")
                .collect::<Result<Vec<_>, _>>()
                .expect("read Arrow output"),
            Binary::Parquet => ParquetRecordBatchReaderBuilder::try_new(file)
                .expect("open Parquet output")
                .build()
                .expect("build Parquet reader")
                .collect::<Result<Vec<_>, _>>()
                .expect("read Parquet output"),
        }
    }
}

pub(super) fn one_column_batch(name: &str, array: ArrayRef) -> RecordBatch {
    let schema = Arc::new(Schema::new(vec![Field::new(
        name,
        array.data_type().clone(),
        true,
    )]));
    RecordBatch::try_new(schema, vec![array]).expect("build temporal fixture batch")
}

pub(super) fn id_and_time(time: ArrayRef) -> RecordBatch {
    let schema = Arc::new(Schema::new(vec![
        Field::new("id", DataType::Int32, true),
        Field::new("t", time.data_type().clone(), true),
    ]));
    RecordBatch::try_new(schema, vec![Arc::new(Int32Array::from(vec![1, 2])), time])
        .expect("build time fixture batch")
}

pub(super) fn micros(values: Vec<Option<i64>>) -> ArrayRef {
    Arc::new(TimestampMicrosecondArray::from(values))
}

pub(super) fn temporal_batch(dates: Vec<Option<i32>>, timestamps: Vec<Option<i64>>) -> RecordBatch {
    let schema = Arc::new(Schema::new(vec![
        Field::new("date", DataType::Date32, true),
        Field::new(
            "timestamp",
            DataType::Timestamp(TimeUnit::Microsecond, None),
            true,
        ),
    ]));
    RecordBatch::try_new(
        schema,
        vec![
            Arc::new(Date32Array::from(dates)),
            Arc::new(TimestampMicrosecondArray::from(timestamps)),
        ],
    )
    .expect("build temporal fixture batch")
}

pub(super) fn nested_temporal_batch(child_name: &str, array: ArrayRef) -> RecordBatch {
    let nested: ArrayRef = Arc::new(StructArray::from(vec![(
        Arc::new(Field::new(child_name, array.data_type().clone(), true)),
        array,
    )]));
    one_column_batch("payload", nested)
}

pub(super) fn fixture(dir: &Path, kind: Binary, batches: &[RecordBatch]) -> PathBuf {
    let input = dir.join(format!("input.{}", kind.extension()));
    kind.write(&input, batches);
    input
}

pub(super) fn refusal(batches: &[RecordBatch], to: OutputFormat) -> (IqlebError, String) {
    refusal_from(Binary::Arrow, batches, to)
}

pub(super) fn refusal_from(
    kind: Binary,
    batches: &[RecordBatch],
    to: OutputFormat,
) -> (IqlebError, String) {
    let dir = tempfile::tempdir().expect("test directory");
    let input = fixture(dir.path(), kind, batches);
    let input_display = input.display().to_string();
    let output = dir.path().join(format!("out.{}", to.extension()));
    std::fs::write(&output, OLD_DESTINATION).expect("seed existing destination");

    let error = match convert(&input, &output, &options_for(to), |_| {}) {
        Err(error) => error,
        Ok(_) => panic!(
            "{to}: conversion silently accepted an unrenderable non-null temporal value and \
             replaced the destination"
        ),
    };

    assert_eq!(
        std::fs::read(&output).expect("read preserved destination"),
        OLD_DESTINATION,
        "{to}: temporal refusal must preserve the old destination"
    );
    assert_eq!(
        names(dir.path()),
        vec![
            format!("input.{}", kind.extension()),
            format!("out.{}", to.extension())
        ],
        "{to}: temporal refusal must remove its staging file"
    );
    (error, input_display)
}

pub(super) fn assert_temporal_error(
    error: &IqlebError,
    path: &str,
    column: &str,
    datatype: &'static str,
    value: impl ToString,
) {
    let value = value.to_string();
    match error {
        IqlebError::TemporalOutOfRange {
            path: actual_path,
            column: actual_column,
            datatype: actual_datatype,
            value: actual_value,
        } => {
            assert_eq!(actual_path, path);
            assert_eq!(actual_column, column);
            assert_eq!(actual_datatype, &datatype);
            assert_eq!(actual_value, &value);
        }
        other => panic!("expected TemporalOutOfRange, got: {other}"),
    }
    assert_eq!(error.kind(), "temporal-out-of-range");
    assert_eq!(
        error.fields(),
        vec![
            ("path", path.to_string()),
            ("column", column.to_string()),
            ("datatype", datatype.to_string()),
            ("value", value.clone()),
        ]
    );
    let message = error.to_string();
    for context in [path, column, datatype, value.as_str(), "null or blank"] {
        assert!(
            message.contains(context),
            "missing {context:?} in {message}"
        );
    }
    assert!(!message.contains("Arrow or Parquet"), "{message}");
}

pub(super) fn convert_to(input: &Path, to: OutputFormat, stem: &str) -> PathBuf {
    let output = input.with_file_name(format!("{stem}.{}", to.extension()));
    convert(input, &output, &options_for(to), |_| {}).expect("conversion should succeed");
    output
}

pub(super) fn json_rows(path: &Path, jsonl: bool) -> Vec<Value> {
    let text = std::fs::read_to_string(path).expect("read JSON output");
    if jsonl {
        text.lines()
            .map(|line| serde_json::from_str(line).expect("parse JSONL row"))
            .collect()
    } else {
        serde_json::from_str(&text).expect("parse JSON rows")
    }
}

pub(super) const INFINITY_MARKER: &str = " (out of range)";
