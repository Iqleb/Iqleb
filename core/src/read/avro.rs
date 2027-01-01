use apache_avro::schema::{ResolvedSchema, Schema as AvroSchema};
use apache_avro::Reader;
use arrow::datatypes::{Field, Schema, SchemaRef};
use std::fs::File;
use std::path::Path;
use std::sync::Arc;

mod batches;
mod blocks;
#[cfg(test)]
mod change_scaling_tests;
mod declared;
mod errors;
mod estimate;
#[cfg(test)]
mod header_bound_tests;
mod names;
mod normalize;
mod oversized;
mod pairing;
mod plan;
#[cfg(test)]
mod reader_scaling_tests;
#[cfg(test)]
mod reference_scaling_tests;
mod render;
mod reuse;
mod schema;
mod schema_depth;
mod strict;
mod temporal;
#[cfg(test)]
mod tests;
mod value;
mod width;

use self::batches::AvroBatches;
use self::blocks::SkipEmptyBlocks;
use self::errors::{header_error, invalid, read_failed};
use self::plan::{
    column_change, needs_strict_union_eof_validation, order_of, plan_value, FieldPlan,
};
use self::reuse::ensure_reuse_within_limit;
use self::schema::validate_schema_resources;
use self::strict::validate_leading_null_unions;
use super::{BatchSource, BATCH_SIZE};
use crate::stats::Order;
use crate::{Detail, IqlebError};

const MAX_AVRO_ALLOCATION_BYTES: usize = 64 * 1024 * 1024;

type AvroReader = Reader<'static, SkipEmptyBlocks<pairing::Input>>;

fn open_reader(path: &Path, file: File) -> Result<(AvroReader, Option<AvroSchema>), IqlebError> {
    let (input, declared) = pairing::open(file);
    let reader = Reader::new(SkipEmptyBlocks::new(input)).map_err(|e| header_error(path, e))?;
    Ok((reader, declared))
}

pub(crate) fn open(path: &Path) -> Result<BatchSource, IqlebError> {
    open_ordered(path).map(|(source, _)| source)
}

pub(crate) fn open_ordered(path: &Path) -> Result<(BatchSource, Vec<Order>), IqlebError> {
    let configured = apache_avro::util::max_allocation_bytes(MAX_AVRO_ALLOCATION_BYTES);
    if configured > MAX_AVRO_ALLOCATION_BYTES {
        return Err(invalid(
            path,
            format!(
                "the Avro allocation ceiling was already fixed at {configured} bytes, above Iqleb's safety limit"
            ),
        ));
    }

    let file = File::open(path).map_err(|e| IqlebError::io(path, e))?;
    let input_bytes = file.metadata().map_err(|e| IqlebError::io(path, e))?.len();
    width::check(path)?;
    let (reader, declared) = open_reader(path, file)?;
    let writer_schema = declared.as_ref().unwrap_or_else(|| reader.writer_schema());
    let AvroSchema::Record(record) = writer_schema else {
        return Err(read_failed(
            path,
            format!(
                "its rows are {} values, and Iqleb reads Avro files whose rows are records.",
                writer_schema.to_string().to_lowercase()
            ),
        ));
    };
    if record.fields.is_empty() {
        return Err(IqlebError::EmptyInput {
            path: path.display().to_string(),
            detail: Detail::None,
        });
    }

    let resolved = ResolvedSchema::try_from(writer_schema).map_err(|e| invalid(path, e))?;
    ensure_reuse_within_limit(writer_schema, resolved.get_names(), path)?;
    validate_schema_resources(
        writer_schema,
        resolved.get_names(),
        "Avro record",
        0,
        &mut Vec::new(),
        path,
    )?;
    declared::check(path)?;
    let fields = record
        .fields
        .iter()
        .map(|field| {
            Ok(FieldPlan {
                name: field.name.clone(),
                value: plan_value(
                    &field.schema,
                    resolved.get_names(),
                    &field.name,
                    0,
                    &mut Vec::new(),
                    path,
                )?,
            })
        })
        .collect::<Result<Vec<_>, IqlebError>>()?;
    let decoded_value_limit = super::guard::expansion_ceiling(input_bytes);
    if fields
        .iter()
        .any(|field| needs_strict_union_eof_validation(&field.value))
    {
        validate_leading_null_unions(path, decoded_value_limit)?;
    }
    let changes = record
        .fields
        .iter()
        .flat_map(|field| column_change(&field.name, &field.schema, resolved.get_names()))
        .collect();
    let orders = fields.iter().map(|field| order_of(&field.value)).collect();
    let schema: SchemaRef = Arc::new(Schema::new(
        fields
            .iter()
            .map(|field| match field.value.decimal_scale() {
                Some(scale) => super::decimal_text_field(&field.name, scale),
                None => Field::new(&field.name, field.value.arrow_type(), true),
            })
            .collect::<Vec<_>>(),
    ));

    let batches = AvroBatches {
        reader,
        fields: Arc::new(fields),
        schema: schema.clone(),
        path: path.to_path_buf(),
        pending: None,
        done: false,
        decoded_value_bytes: 0,
        decoded_value_limit,
    };

    let source = BatchSource {
        schema,
        total_rows: None,
        bytes_read: None,
        batches: Box::new(batches),
        note: crate::note::column_changes_note(changes),
        metadata_stats: None,
    };
    Ok((source, orders))
}
