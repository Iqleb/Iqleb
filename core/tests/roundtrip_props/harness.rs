use arrow::array::{
    ArrayRef, BooleanArray, Date32Array, Float64Array, Int64Array, ListArray, RecordBatch,
    StringArray, StructArray, TimestampMicrosecondArray,
};
use arrow::buffer::{NullBuffer, OffsetBuffer};
use arrow::datatypes::{DataType, Field, Fields, Schema, TimeUnit};
use iqleb_core::{convert, ConvertOptions, OutputFormat};
use parquet::arrow::ArrowWriter;
use serde_json::{Map, Value};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::model::{Cell, ColType, Column, Dataset, Leaf};

pub(crate) fn arrow_type(leaf: Leaf) -> DataType {
    match leaf {
        Leaf::Int => DataType::Int64,
        Leaf::Float => DataType::Float64,
        Leaf::Str => DataType::Utf8,
        Leaf::Bool => DataType::Boolean,
        Leaf::Timestamp => DataType::Timestamp(TimeUnit::Microsecond, None),
        Leaf::Date => DataType::Date32,
    }
}

pub(crate) fn struct_fields(fields: &[(String, Leaf)]) -> Fields {
    fields
        .iter()
        .map(|(name, leaf)| Field::new(name, arrow_type(*leaf), true))
        .collect::<Vec<_>>()
        .into()
}

pub(crate) fn list_field(leaf: Leaf) -> Arc<Field> {
    Arc::new(Field::new("item", arrow_type(leaf), true))
}

pub(crate) fn column_type(ty: &ColType) -> DataType {
    match ty {
        ColType::Scalar(leaf) => arrow_type(*leaf),
        ColType::Struct(fields) => DataType::Struct(struct_fields(fields)),
        ColType::List(leaf) => DataType::List(list_field(*leaf)),
    }
}

pub(crate) fn leaf_array(leaf: Leaf, cells: &[Cell]) -> ArrayRef {
    macro_rules! collect {
        ($array:ty, $pat:pat => $value:expr) => {
            Arc::new(
                cells
                    .iter()
                    .map(|c| match c {
                        $pat => Some($value),
                        _ => None,
                    })
                    .collect::<$array>(),
            )
        };
    }
    match leaf {
        Leaf::Int => collect!(Int64Array, Cell::Int(v) => *v),
        Leaf::Float => collect!(Float64Array, Cell::Float(v) => *v),
        Leaf::Str => collect!(StringArray, Cell::Str(v) => v.clone()),
        Leaf::Bool => collect!(BooleanArray, Cell::Bool(v) => *v),
        Leaf::Timestamp => collect!(TimestampMicrosecondArray, Cell::Timestamp(v) => *v),
        Leaf::Date => collect!(Date32Array, Cell::Date(v) => *v),
    }
}

pub(crate) fn column_array(column: &Column) -> ArrayRef {
    let nulls: NullBuffer = column.cells.iter().map(|c| !c.is_null()).collect();
    match &column.ty {
        ColType::Scalar(leaf) => leaf_array(*leaf, &column.cells),
        ColType::Struct(fields) => {
            let children: Vec<ArrayRef> = fields
                .iter()
                .enumerate()
                .map(|(i, (_, leaf))| {
                    let values: Vec<Cell> = column
                        .cells
                        .iter()
                        .map(|c| match c {
                            Cell::Struct(values) => values[i].clone(),
                            _ => Cell::Null,
                        })
                        .collect();
                    leaf_array(*leaf, &values)
                })
                .collect();
            Arc::new(StructArray::new(
                struct_fields(fields),
                children,
                Some(nulls),
            ))
        }
        ColType::List(leaf) => {
            let mut offsets = Vec::with_capacity(column.cells.len() + 1);
            let mut flat = Vec::new();
            offsets.push(0i32);
            for cell in &column.cells {
                if let Cell::List(items) = cell {
                    flat.extend(items.iter().cloned());
                }
                offsets.push(flat.len() as i32);
            }
            Arc::new(ListArray::new(
                list_field(*leaf),
                OffsetBuffer::new(offsets.into()),
                leaf_array(*leaf, &flat),
                Some(nulls),
            ))
        }
    }
}

pub(crate) fn write_seed(dir: &Path, dataset: &Dataset) -> PathBuf {
    let schema = Arc::new(Schema::new(
        dataset
            .columns
            .iter()
            .map(|c| Field::new(&c.name, column_type(&c.ty), true))
            .collect::<Vec<_>>(),
    ));
    let arrays: Vec<ArrayRef> = dataset.columns.iter().map(column_array).collect();
    let batch = RecordBatch::try_new(schema.clone(), arrays).expect("the model builds a batch");

    let path = dir.join("seed.parquet");
    let file = File::create(&path).expect("create the seed");
    let mut writer = ArrowWriter::try_new(file, schema, None).expect("open the parquet writer");
    writer.write(&batch).expect("write the seed batch");
    writer.close().expect("close the seed");
    path
}

pub(crate) fn convert_to(input: &Path, output: &Path, to: OutputFormat) -> Result<(), String> {
    let options = ConvertOptions {
        to,
        ..Default::default()
    };
    convert(input, output, &options, |_| {})
        .map(|_report| ())
        .map_err(|e| e.to_string())
}

pub(crate) fn split_json_array(text: &str) -> Result<Vec<String>, String> {
    let body = text
        .trim_end()
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .ok_or_else(|| format!("not a top-level JSON array: {text:?}"))?;
    if body.trim().is_empty() {
        return Ok(Vec::new());
    }
    Ok(body.split(",\n  ").map(|s| s.trim().to_string()).collect())
}

pub(crate) fn read_back_row_texts(path: &Path) -> Result<Vec<String>, String> {
    let is_jsonl = path.extension().and_then(|e| e.to_str()) == Some("jsonl");
    let to = if is_jsonl {
        OutputFormat::Json
    } else {
        OutputFormat::Jsonl
    };
    let observed = path.with_file_name(format!("observed.{}", to.extension()));
    convert_to(path, &observed, to)?;
    let text = std::fs::read_to_string(&observed).map_err(|e| e.to_string())?;
    if is_jsonl {
        split_json_array(&text)
    } else {
        Ok(text.lines().map(str::to_string).collect())
    }
}

pub(crate) fn round_trip(
    dir: &Path,
    dataset: &Dataset,
    to: OutputFormat,
) -> Result<Vec<String>, String> {
    let seed = write_seed(dir, dataset);
    let out = dir.join(format!("out.{}", to.extension()));
    convert_to(&seed, &out, to)?;
    read_back_row_texts(&out)
}

pub(crate) fn first_difference(expected: &str, observed: &str) -> String {
    let parse = |s: &str| serde_json::from_str::<Map<String, Value>>(s).ok();
    if let (Some(want), Some(got)) = (parse(expected), parse(observed)) {
        for (key, value) in &want {
            match got.get(key) {
                None => return format!("column {key:?} is missing"),
                Some(other) if other != value => {
                    return format!("column {key:?}: expected {value} got {other}")
                }
                Some(_) => {}
            }
        }
        for key in got.keys() {
            if !want.contains_key(key) {
                return format!("column {key:?} appeared from nowhere");
            }
        }
    }
    format!("expected {expected} got {observed}")
}

pub(crate) fn one_column(ty: ColType, cells: Vec<Cell>, to: OutputFormat) -> Vec<Value> {
    let dir = tempfile::tempdir().expect("tempdir");
    let dataset = Dataset {
        columns: vec![Column {
            name: "v".to_string(),
            ty,
            cells,
        }],
    };
    round_trip(dir.path(), &dataset, to)
        .expect("the round trip should succeed")
        .iter()
        .map(|row| {
            serde_json::from_str::<Map<String, Value>>(row).expect("a row is an object")["v"]
                .clone()
        })
        .collect()
}
