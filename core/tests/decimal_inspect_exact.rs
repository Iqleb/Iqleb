use arrow::array::{ArrayRef, Decimal128Array, Decimal256Array, RecordBatch};
use arrow::datatypes::{i256, DataType, Field, Schema};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::common::inspect;

fn write_parquet(dir: &Path, columns: Vec<(&str, ArrayRef)>) -> PathBuf {
    let fields: Vec<Field> = columns
        .iter()
        .map(|(name, array)| Field::new(*name, array.data_type().clone(), true))
        .collect();
    let schema = Arc::new(Schema::new(fields));
    let batch = RecordBatch::try_new(
        schema,
        columns.into_iter().map(|(_, array)| array).collect(),
    )
    .unwrap();
    let path = dir.join("wide.parquet");
    crate::common::arrow_fixtures::write_parquet(&path, &batch);
    path
}

fn bounds(path: &Path) -> Vec<(Option<String>, Option<String>)> {
    inspect(path)
        .columns
        .into_iter()
        .map(|column| (column.stats.min, column.stats.max))
        .collect()
}

fn text(value: &str) -> Option<String> {
    Some(value.to_string())
}

#[test]
fn parquet_decimal128_extremes_keep_every_digit() {
    let dir = tempfile::tempdir().unwrap();
    let wide = Decimal128Array::from(vec![12810, 999, -12810, 5])
        .with_data_type(DataType::Decimal128(3, 2));
    let ordinary = Decimal128Array::from(vec![12810, 999, -250, 5])
        .with_data_type(DataType::Decimal128(10, 2));
    let source = write_parquet(
        dir.path(),
        vec![("wide", Arc::new(wide)), ("ordinary", Arc::new(ordinary))],
    );
    assert_eq!(
        bounds(&source),
        [
            (text("-128.10"), text("128.10")),
            (text("-2.50"), text("128.10"))
        ]
    );
}

#[test]
fn parquet_decimal256_extremes_keep_every_digit() {
    let dir = tempfile::tempdir().unwrap();
    let wide = Decimal256Array::from(vec![i256::from_i128(12810), i256::from_i128(-7)])
        .with_data_type(DataType::Decimal256(3, 2));
    let source = write_parquet(dir.path(), vec![("wide", Arc::new(wide))]);
    assert_eq!(bounds(&source), [(text("-0.07"), text("128.10"))]);
}
