use std::fs::File;
use std::io;
use std::path::Path;
use std::sync::Arc;

use arrow::array::{
    ArrayRef, BooleanBuilder, Date32Builder, Float64Builder, Int64Builder, RecordBatch,
    StringBuilder, TimestampMicrosecondBuilder,
};
use arrow::datatypes::{DataType, Field, Schema, SchemaRef, TimeUnit};
use arrow::ipc::writer::FileWriter;
use parquet::arrow::ArrowWriter;
use parquet::basic::{Compression, ZstdLevel};
use parquet::file::properties::WriterProperties;

use super::rows::{Row, Rows, SCHEMA};

const BATCH_ROWS: usize = 65_536;
const ROW_GROUP_ROWS: usize = 1_048_576;

#[derive(Clone, Copy)]
pub(crate) enum Codec {
    Snappy,
    Zstd,
}

fn schema() -> SchemaRef {
    let fields = SCHEMA.iter().map(|(name, kind)| {
        let data_type = match *kind {
            "int64" => DataType::Int64,
            "float64" => DataType::Float64,
            "bool" => DataType::Boolean,
            "date32" => DataType::Date32,
            "timestamp_us" => DataType::Timestamp(TimeUnit::Microsecond, None),
            _ => DataType::Utf8,
        };
        Field::new(*name, data_type, *name == "note")
    });
    Arc::new(Schema::new(fields.collect::<Vec<_>>()))
}

fn batch(schema: &SchemaRef, rows: &[Row]) -> io::Result<RecordBatch> {
    let ints = |value: fn(&Row) -> i64| -> ArrayRef {
        let mut builder = Int64Builder::with_capacity(rows.len());
        rows.iter().for_each(|row| builder.append_value(value(row)));
        Arc::new(builder.finish())
    };
    let floats = |value: fn(&Row) -> f64| -> ArrayRef {
        let mut builder = Float64Builder::with_capacity(rows.len());
        rows.iter().for_each(|row| builder.append_value(value(row)));
        Arc::new(builder.finish())
    };
    let strings = |value: fn(&Row) -> Option<&str>| -> ArrayRef {
        let mut builder = StringBuilder::new();
        rows.iter()
            .for_each(|row| builder.append_option(value(row)));
        Arc::new(builder.finish())
    };
    let mut active = BooleanBuilder::with_capacity(rows.len());
    let mut dates = Date32Builder::with_capacity(rows.len());
    let mut stamps = TimestampMicrosecondBuilder::with_capacity(rows.len());
    for row in rows {
        active.append_value(row.active);
        dates.append_value(row.days);
        stamps.append_value(row.micros);
    }
    let columns: Vec<ArrayRef> = vec![
        ints(|row| row.id),
        ints(|row| row.account_id),
        floats(Row::amount),
        floats(Row::tax_rate),
        ints(|row| row.quantity),
        Arc::new(active.finish()),
        Arc::new(dates.finish()),
        Arc::new(stamps.finish()),
        strings(|row| Some(row.region)),
        strings(|row| Some(row.category)),
        strings(|row| Some(row.status)),
        strings(|row| row.note.as_deref()),
    ];
    RecordBatch::try_new(schema.clone(), columns).map_err(io::Error::other)
}

fn batches(
    rows: u64,
    seed: u64,
    mut write: impl FnMut(RecordBatch) -> io::Result<()>,
) -> io::Result<()> {
    let schema = schema();
    let mut source = Rows::new(seed).take(rows as usize).peekable();
    while source.peek().is_some() {
        let chunk: Vec<Row> = source.by_ref().take(BATCH_ROWS).collect();
        write(batch(&schema, &chunk)?)?;
    }
    Ok(())
}

pub(crate) fn parquet(path: &Path, rows: u64, seed: u64, codec: Codec) -> io::Result<()> {
    let compression = match codec {
        Codec::Snappy => Compression::SNAPPY,
        Codec::Zstd => Compression::ZSTD(ZstdLevel::try_new(3).map_err(io::Error::other)?),
    };
    let properties = WriterProperties::builder()
        .set_compression(compression)
        .set_max_row_group_row_count(Some(ROW_GROUP_ROWS))
        .build();
    let mut writer = ArrowWriter::try_new(File::create(path)?, schema(), Some(properties))
        .map_err(io::Error::other)?;
    batches(rows, seed, |batch| {
        writer.write(&batch).map_err(io::Error::other)
    })?;
    writer.close().map_err(io::Error::other)?;
    Ok(())
}

pub(crate) fn arrow_ipc(path: &Path, rows: u64, seed: u64) -> io::Result<()> {
    let mut writer =
        FileWriter::try_new(File::create(path)?, &schema()).map_err(io::Error::other)?;
    batches(rows, seed, |batch| {
        writer.write(&batch).map_err(io::Error::other)
    })?;
    writer.finish().map_err(io::Error::other)
}
