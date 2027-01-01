//! Nested value rendering and flattening.

mod empty_struct;
mod flatten;
mod json_text;
pub(crate) mod non_finite;
mod prefix;
mod prepare;
mod temporal;
mod value;

#[cfg(test)]
mod fallback_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod zoned_tests;

#[cfg(any(test, feature = "fuzzing"))]
pub(crate) use json_text::nested_to_json_string;
pub(crate) use json_text::{map_key_collision, nested_to_json_cells, write_float, write_text};
pub(crate) use prefix::nested_value_prefix;
pub(crate) use prepare::prepare_for;
pub(crate) use temporal::{
    render_date32, render_text_date32, render_text_timestamp_us, render_timestamp_us, time_to_text,
};
pub(crate) use value::array_value_to_json;

use arrow::datatypes::{DataType, SchemaRef};

pub(crate) fn is_nested(dt: &DataType) -> bool {
    matches!(
        dt,
        DataType::Struct(_)
            | DataType::List(_)
            | DataType::LargeList(_)
            | DataType::FixedSizeList(_, _)
            | DataType::ListView(_)
            | DataType::LargeListView(_)
            | DataType::Map(_, _)
    )
}

pub(crate) fn schema_has_nested(schema: &SchemaRef) -> bool {
    schema.fields().iter().any(|f| is_nested(f.data_type()))
}

pub(crate) const MAX_NESTED_DEPTH: u32 = 32;

pub(crate) const MAX_NESTED_CELL_BYTES: usize = 16 * 1024 * 1024;
