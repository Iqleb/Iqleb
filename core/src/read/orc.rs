//! Bounded ORC input and schema validation.

use arrow::datatypes::SchemaRef;
use orc_rust::projection::ProjectionMask;
use orc_rust::schema::TimestampPrecision;
use orc_rust::ArrowReaderBuilder;
use std::fs::File;
use std::path::Path;
use std::sync::Arc;

use self::admission::StripeLimits;
use self::chunks::{GuardedFile, MAX_ORC_CHUNK_BYTES};
use self::errors::orc_error;
use self::list_elements::list_columns;
use self::panic_guard::{guarded, PanicGuarded};
use self::schema_tree::validate_schema_tree;
use self::stream_layout::column_shapes;
use self::stream_sets::fixed_width_columns;
use self::stripes::{batch_rows, text_spans, StripeBatches};
use self::tail::preflight;
use self::text_charge::text_projection;
#[cfg(test)]
use super::BATCH_SIZE;
use super::{parquet, BatchSource};
use crate::convert::admission::MAX_BATCH_BYTES;
use crate::format::InputFormat;
use crate::stats::Order;
use crate::types::check_duplicate_fields;
use crate::{Detail, IqlebError};

pub(crate) fn open(path: &Path) -> Result<BatchSource, IqlebError> {
    open_ordered(path).map(|(source, _)| source)
}

pub(crate) fn open_ordered(path: &Path) -> Result<(BatchSource, Vec<Order>), IqlebError> {
    open_limited(path, StripeLimits::standard(path))
}

fn open_limited(
    path: &Path,
    limits: StripeLimits,
) -> Result<(BatchSource, Vec<Order>), IqlebError> {
    let file = File::open(path).map_err(|e| IqlebError::io(path, e))?;
    let tail = preflight(path, &file)?;
    let (timestamps, types_charge) = guarded(path, || {
        validate_schema_tree(path, &file, &tail, &limits.budget)
    })?;
    let stripe_file = GuardedFile::new(
        file.try_clone().map_err(|e| IqlebError::io(path, e))?,
        tail.file_len,
        limits.chunk,
    );
    let guarded_file = GuardedFile::new(file, tail.file_len, MAX_ORC_CHUNK_BYTES);

    let (reader, schema, plans, total_rows, orders, changes) = guarded(path, || {
        let builder = ArrowReaderBuilder::try_new(guarded_file)
            .map_err(|e| orc_error(path, &e))?
            .with_timestamp_precision(TimestampPrecision::Microsecond);
        let input_schema = builder.schema();
        check_duplicate_fields(input_schema.fields(), InputFormat::Orc)?;
        if input_schema.fields().is_empty() {
            return Err(IqlebError::EmptyInput {
                path: path.display().to_string(),
                detail: Detail::None,
            });
        }
        let orders = crate::stats::orders_of(&input_schema);
        let mut plans =
            Vec::with_capacity(input_schema.fields().len().min(MAX_PREALLOCATED_COLUMNS));
        let mut fields =
            Vec::with_capacity(input_schema.fields().len().min(MAX_PREALLOCATED_COLUMNS));
        let mut changes = Vec::new();
        for field in input_schema.fields() {
            let (target, plan) = plan_orc_field(field)?;
            if !matches!(field.data_type(), arrow::datatypes::DataType::Timestamp(..)) {
                changes.extend(parquet::column_change_noting(
                    field,
                    matches!(plan, parquet::Normalize::NestedToJson),
                    false,
                ));
            }
            fields.push(super::projected_field(field, target));
            plans.push(plan);
        }
        let schema: SchemaRef = Arc::new(arrow::datatypes::Schema::new(fields));
        let total_rows = builder.file_metadata().number_of_rows();
        let rows = batch_rows(&text_spans(builder.file_metadata()), MAX_BATCH_BYTES);
        let projected = builder
            .file_metadata()
            .root_data_type()
            .project(&ProjectionMask::all());
        let lists = list_columns(builder.file_metadata().root_data_type());
        let fixed_width = fixed_width_columns(builder.file_metadata().root_data_type());
        let shapes = column_shapes(builder.file_metadata().root_data_type());
        let text = text_projection(builder.file_metadata().root_data_type());
        let reader = StripeBatches {
            schema: builder.schema(),
            builder,
            reader: stripe_file,
            projected,
            batch_rows: rows,
            stripe_rows: rows,
            text,
            next_stripe: 0,
            current: None,
            path: path.to_path_buf(),
            compression: tail.compression,
            timestamps,
            limits,
            charge: None,
            lists,
            fixed_width,
            shapes,
            list_charge: None,
        };
        Ok((reader, schema, plans, total_rows, orders, changes))
    })?;

    drop(types_charge);
    let schema_for_iter = schema.clone();
    let path_for_iter = path.to_path_buf();
    let batches = reader.map(move |batch| {
        let batch = batch?;
        parquet::normalize_batch(&path_for_iter, &schema_for_iter, &plans, false, batch)
    });
    let batches = PanicGuarded {
        inner: Some(batches),
        path: path.to_path_buf(),
    };

    let source = BatchSource {
        schema,
        total_rows: Some(total_rows),
        bytes_read: None,
        batches: Box::new(batches),
        note: crate::note::column_changes_note(changes),
        metadata_stats: None,
    };
    Ok((source, orders))
}

fn plan_orc_field(
    field: &arrow::datatypes::Field,
) -> Result<(arrow::datatypes::DataType, parquet::Normalize), IqlebError> {
    parquet::plan_for(field).map_err(|e| match e {
        IqlebError::UnsupportedParquetColumn { column, datatype } => {
            let datatype = match field.data_type() {
                arrow::datatypes::DataType::Union(..) => "a union".to_owned(),
                _ => datatype,
            };
            IqlebError::UnsupportedArrowColumn { column, datatype }
        }
        other => other,
    })
}

#[cfg(test)]
use self::{
    compression::{decompress_block, decompress_footer},
    errors::read_error,
    tail::{postscript_lengths, read_varint, MAX_ORC_METADATA_BYTES},
};
#[cfg(test)]
use crate::nested::MAX_NESTED_DEPTH;
#[cfg(test)]
use arrow::array::RecordBatch;
#[cfg(test)]
use arrow::error::ArrowError;
#[cfg(test)]
use orc_rust::error::OrcError;
#[cfg(test)]
use orc_rust::proto;
#[cfg(test)]
use orc_rust::reader::ChunkReader;
#[cfg(test)]
use prost::Message;
#[cfg(test)]
use std::io;
#[cfg(test)]
use std::path::PathBuf;

const MAX_PREALLOCATED_COLUMNS: usize = 16 * 1024;

mod admission;
mod chunks;
mod compression;
mod errors;
mod length_runs;
mod list_elements;
mod panic_guard;
mod present_counts;
mod schema_tree;
mod stream_layout;
mod stream_sets;
mod stripes;
mod tail;
mod text_charge;
mod wire_counts;
mod writer_zone;

#[cfg(test)]
mod batch_budget_tag_tests;

#[cfg(test)]
mod damaged_footer_codec_tests;

#[cfg(test)]
mod wire_counts_tests;

#[cfg(test)]
mod union_column_tests;

#[cfg(test)]
mod input_open_file_limit_tests;

#[cfg(test)]
mod wide_text_batch_tests;

#[cfg(test)]
mod stripe_admission_tests;

#[cfg(test)]
mod stream_sets_tests;
#[cfg(test)]
mod stripe_scaling_tests;
#[cfg(test)]
mod text_charge_tests;

#[cfg(test)]
mod damaged_column_tests;

#[cfg(test)]
mod present_counts_tests;

#[cfg(test)]
mod tests;
