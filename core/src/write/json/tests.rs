use arrow::array::*;
use arrow::buffer::{NullBuffer, OffsetBuffer};
use arrow::datatypes::{DataType, Field, Fields, Int32Type, Schema};
use serde_json::json;
use std::path::Path;
use std::sync::Arc;

use super::*;
use crate::read::json::MAX_JSON_RECORD_BYTES;

mod cells;
mod jobs;
mod limits;

fn batch(columns: Vec<(&str, ArrayRef)>) -> RecordBatch {
    let fields: Vec<Field> = columns
        .iter()
        .map(|(name, array)| Field::new(*name, array.data_type().clone(), true))
        .collect();
    RecordBatch::try_new(
        Arc::new(Schema::new(fields)),
        columns.into_iter().map(|(_, array)| array).collect(),
    )
    .unwrap()
}

fn target<'a>(display: &'a str, layout: &'a Layout) -> Target<'a> {
    Target {
        input: Path::new("in.parquet"),
        display: Path::new(display),
        layout,
    }
}

fn written(batches: &[RecordBatch], layout: &Layout, jobs: usize) -> (Vec<u8>, Option<IqlebError>) {
    let mut out = Vec::new();
    let batches = batches.iter().cloned().map(Ok);
    let target = target("out.json", layout);
    let error = write_batches(batches, &mut out, target, || jobs, &mut |_| ()).err();
    (out, error)
}

fn through_a_map(batches: &[RecordBatch]) -> (Vec<u8>, Option<IqlebError>) {
    let mut out = Vec::new();
    for batch in batches {
        for row in 0..batch.num_rows() {
            let mut object = serde_json::Map::new();
            for (col, field) in batch.schema_ref().fields().iter().enumerate() {
                match cell_to_json(batch, col, row, Path::new("in.parquet")) {
                    Ok(value) => object.insert(field.name().clone(), value),
                    Err(error) => return (out, Some(error)),
                };
            }
            out.extend(serde_json::to_vec(&Value::Object(object)).unwrap());
            out.push(b'\n');
        }
    }
    (out, None)
}

fn assert_same(batches: &[RecordBatch]) {
    let (expected, refusal) = through_a_map(batches);
    for jobs in 0..=4 {
        let (found, error) = written(batches, &LINES, jobs);
        assert!(
            found == expected,
            "{jobs} jobs: {}",
            String::from_utf8_lossy(&found)
        );
        assert_eq!(
            error.map(|e| e.to_string()),
            refusal.as_ref().map(ToString::to_string)
        );
    }
}
