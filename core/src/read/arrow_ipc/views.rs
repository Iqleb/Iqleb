use arrow::array::{Array, ArrayRef, AsArray};
use arrow::datatypes::DataType;
use std::path::Path;
use std::sync::Arc;

use super::errors::over_expansion;
use crate::convert::admission::{over_budget, too_large};
use crate::convert::resources::process_resources;
use crate::read::guard::{run_end_excess, view_expansion_excess_by_plan};
use crate::IqlebError;

pub(super) fn check_plan_expansion(
    path: &Path,
    cast: &[(&str, &ArrayRef)],
    json_text: &[(&str, &ArrayRef)],
    limit: usize,
) -> Result<(), IqlebError> {
    match view_expansion_excess_by_plan(cast, json_text, limit) {
        Some((name, total)) => Err(over_expansion(path, name, total, limit)),
        None => Ok(()),
    }
}

pub(super) fn check_run_end_expansion(
    path: &Path,
    columns: &[(&str, &ArrayRef)],
) -> Result<(), IqlebError> {
    let budget = process_resources().limits().1;
    match run_end_excess(columns, budget) {
        Some((_, total)) => Err(too_large(
            path,
            "Arrow IPC run-end-encoded batch",
            usize::try_from(total).unwrap_or(usize::MAX),
            budget,
        )),
        None => Ok(()),
    }
}

const NESTED_ELEMENT_BYTES: u128 = 64;

fn declared_bytes(array: &ArrayRef, nested: bool) -> u128 {
    let child: ArrayRef = match array.data_type() {
        DataType::Null if nested => return array.len() as u128 * NESTED_ELEMENT_BYTES,
        DataType::Struct(fields) if nested && fields.is_empty() => {
            return array.len() as u128 * NESTED_ELEMENT_BYTES
        }
        DataType::Struct(_) => {
            return array
                .as_struct()
                .columns()
                .iter()
                .map(|child| declared_bytes(child, nested))
                .fold(0, u128::saturating_add)
        }
        DataType::List(_) => array.as_list::<i32>().values().clone(),
        DataType::LargeList(_) => array.as_list::<i64>().values().clone(),
        DataType::ListView(_) => array.as_list_view::<i32>().values().clone(),
        DataType::LargeListView(_) => array.as_list_view::<i64>().values().clone(),
        DataType::FixedSizeList(_, _) => array.as_fixed_size_list().values().clone(),
        DataType::Map(_, _) => Arc::new(array.as_map().entries().clone()),
        _ => return 0,
    };
    declared_bytes(&child, true)
}

pub(super) fn check_declared_counts(
    path: &Path,
    columns: &[(&str, &ArrayRef)],
) -> Result<(), IqlebError> {
    let limit = process_resources().limits().1;
    let bytes = columns
        .iter()
        .map(|(_, column)| declared_bytes(column, false))
        .fold(0, u128::saturating_add);
    if bytes <= limit as u128 / 2 {
        return Ok(());
    }
    let required = usize::try_from(bytes.saturating_mul(2)).unwrap_or(usize::MAX);
    Err(over_budget(
        path,
        "Arrow IPC nested list element counts",
        required,
        limit,
        required,
    ))
}
