// Arrow IPC file reader.

use arrow::datatypes::{Schema, SchemaRef};
use arrow::ipc::reader::FileReader;
use std::fs::File;
use std::path::Path;
use std::sync::Arc;

mod accumulate;
mod batches;
mod deltas;
mod errors;
mod extension;
mod footer;
mod masked;
mod message;
mod normalize;
mod padded;
mod views;

use super::guard::Budget;
use accumulate::{Accumulated, OpenError};
use batches::{guarded, IpcBatches, PanicGuardedBatches, Source};
use errors::{library_refusal, refuse, DAMAGED_MESSAGE};
use footer::preflight;
use normalize::{normalize_batch, plan_for, Normalize};
use padded::{footer_schema, is_text_error, text_column, PaddedDictionaries};

use super::BatchSource;
use super::{decimal_text, decoded_type, refuse_unit_overflow};
use crate::format::InputFormat;
use crate::stats::Order;
use crate::types::check_duplicate_fields;
use crate::{Detail, IqlebError};

const MAX_PREALLOCATED_FIELDS: usize = 1 << 12;

pub(crate) fn open(path: &Path) -> Result<BatchSource, IqlebError> {
    open_with(path, false).map(|(source, _)| source)
}

pub(crate) fn open_ordered(path: &Path) -> Result<(BatchSource, Vec<Order>), IqlebError> {
    open_with(path, true)
}

fn open_with(path: &Path, marked_times: bool) -> Result<(BatchSource, Vec<Order>), IqlebError> {
    let file = File::open(path).map_err(|e| IqlebError::io(path, e))?;
    let budget = Budget::for_conversion(path);
    let (total_rows, source, padded) = guarded(path, || {
        let checked = preflight(path, &file, &budget)?;
        let total_rows = checked.map(|(rows, _)| rows);
        if checked.is_some_and(|(_, realigned)| realigned) {
            let damaged = || refuse(path, DAMAGED_MESSAGE);
            let schema = footer_schema(&file).ok_or_else(damaged)?;
            let padded = PaddedDictionaries::open(
                &file,
                schema.clone(),
                DAMAGED_MESSAGE.to_string(),
                &budget,
            )?
            .ok_or_else(damaged)?;
            return Ok((total_rows, Source::Realigned(file, schema), Some(padded)));
        }
        let refused = |e| {
            let located = is_text_error(&e).then(|| text_column(path, None)).flatten();
            located.unwrap_or_else(|| library_refusal(path, e))
        };
        let opened = Accumulated::open(&file, &budget).map_err(|e| match e {
            OpenError::Library(e) => refused(e),
            OpenError::Refused(e) => e,
        })?;
        if let Some(accumulated) = opened {
            return Ok((total_rows, Source::Accumulated(file, accumulated), None));
        }
        let reader = FileReader::try_new(file, None).map_err(refused)?;
        Ok((total_rows, Source::Reader(reader), None))
    })?;

    let input_schema = source.schema();
    let reader = IpcBatches {
        source,
        index: 0,
        padded,
        path: path.to_path_buf(),
        budget: budget.clone(),
        refusal: None,
    };
    if input_schema.fields().is_empty() {
        return Err(IqlebError::EmptyInput {
            path: path.display().to_string(),
            detail: Detail::None,
        });
    }
    check_duplicate_fields(input_schema.fields(), InputFormat::Arrow)?;
    let orders = crate::stats::orders_of(&input_schema);
    let mut plans = Vec::with_capacity(input_schema.fields().len().min(MAX_PREALLOCATED_FIELDS));
    let mut fields = Vec::with_capacity(input_schema.fields().len().min(MAX_PREALLOCATED_FIELDS));
    let mut changes = Vec::new();
    for field in input_schema.fields() {
        let (target, plan) = plan_for(field)?;
        changes.extend(super::parquet::column_change(
            field,
            matches!(plan, Normalize::NestedToJson),
        ));
        changes.extend(extension::column_change(field));
        fields.push(super::projected_field(field, target));
        plans.push(plan);
    }
    let schema: SchemaRef = Arc::new(Schema::new_with_metadata(
        fields,
        input_schema.metadata().clone(),
    ));

    let path_owned = path.to_path_buf();
    let schema_for_iter = schema.clone();
    let guard_path = path_owned.clone();
    let batches = PanicGuardedBatches {
        inner: Some(super::guard::shrunk(reader, path, move |batch| {
            normalize_batch(&path_owned, &schema_for_iter, &plans, marked_times, batch)
        })),
        path: guard_path,
    };

    let source = BatchSource {
        schema,
        total_rows,
        bytes_read: None,
        batches: Box::new(batches),
        note: crate::note::column_changes_note(changes),
        metadata_stats: None,
    };
    Ok((source, orders))
}

#[cfg(test)]
mod accumulator_join_tests;

#[cfg(test)]
mod accumulator_steps_tests;

#[cfg(test)]
mod accumulator_tests;

#[cfg(test)]
mod batch_budget_tag_tests;

#[cfg(test)]
mod charge_tests;

#[cfg(test)]
mod delta_steps_tests;

#[cfg(test)]
mod input_open_file_limit_tests;

#[cfg(test)]
mod message_tests;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod text_column_tests;

#[cfg(test)]
mod view_expansion_tests;
