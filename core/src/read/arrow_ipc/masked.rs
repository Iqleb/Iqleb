use arrow::array::{make_array, ArrayData, RecordBatch};
use arrow::buffer::NullBuffer;
use arrow::datatypes::{DataType, Field, FieldRef, Schema, SchemaRef};
use arrow::error::ArrowError;
use std::sync::Arc;

const MAX_PREALLOCATED_COLUMNS: usize = 16 * 1024;

const CHILD_NULLS: &str = "non-nullable child";

pub(super) fn is_nested_nulls(message: &str) -> bool {
    message.contains(CHILD_NULLS) || message.contains("unmasked nulls for non-nullable")
}

fn relaxed_type(data_type: &DataType) -> DataType {
    match data_type {
        DataType::Struct(fields) => DataType::Struct(fields.iter().map(relaxed_field).collect()),
        DataType::List(field) => DataType::List(relaxed_field(field)),
        DataType::LargeList(field) => DataType::LargeList(relaxed_field(field)),
        DataType::FixedSizeList(field, size) => {
            DataType::FixedSizeList(relaxed_field(field), *size)
        }
        DataType::Map(entries, sorted) => {
            let relaxed = match entries.data_type() {
                DataType::Struct(fields) if fields.len() == 2 => DataType::Struct(
                    [fields[0].clone(), relaxed_field(&fields[1])]
                        .into_iter()
                        .collect(),
                ),
                other => other.clone(),
            };
            DataType::Map(
                Arc::new(entries.as_ref().clone().with_data_type(relaxed)),
                *sorted,
            )
        }
        other => other.clone(),
    }
}

fn relaxed_field(field: &FieldRef) -> FieldRef {
    Arc::new(
        field
            .as_ref()
            .clone()
            .with_data_type(relaxed_type(field.data_type()))
            .with_nullable(true),
    )
}

pub(super) fn relaxed_schema(schema: &Schema) -> SchemaRef {
    let fields: Vec<Field> = schema
        .fields()
        .iter()
        .map(|field| {
            field
                .as_ref()
                .clone()
                .with_data_type(relaxed_type(field.data_type()))
        })
        .collect();
    Arc::new(Schema::new_with_metadata(fields, schema.metadata().clone()))
}

fn covered_by(parent: Option<&NullBuffer>, own: Option<&NullBuffer>) -> Option<NullBuffer> {
    NullBuffer::union(parent, own)
}

fn restored(
    data: &ArrayData,
    strict: &DataType,
    covered: Option<&NullBuffer>,
) -> Result<ArrayData, ArrowError> {
    let (fields, child_cover): (Vec<FieldRef>, Option<NullBuffer>) = match strict {
        DataType::Struct(fields) => (
            fields.iter().cloned().collect(),
            covered_by(covered, data.nulls()),
        ),
        DataType::FixedSizeList(field, size) => (
            vec![field.clone()],
            covered_by(covered, data.nulls()).map(|nulls| nulls.expand(*size as usize)),
        ),
        DataType::List(field) | DataType::LargeList(field) | DataType::Map(field, _) => {
            (vec![field.clone()], None)
        }
        _ => return Ok(data.clone()),
    };
    let mut children = Vec::with_capacity(fields.len().min(MAX_PREALLOCATED_COLUMNS));
    for (child, field) in data.child_data().iter().zip(&fields) {
        let mut rebuilt = restored(child, field.data_type(), child_cover.as_ref())?;
        if !field.is_nullable() {
            if let Some(nulls) = rebuilt.nulls() {
                if !child_cover
                    .as_ref()
                    .is_some_and(|mask| mask.contains(nulls))
                {
                    return Err(ArrowError::InvalidArgumentError(format!(
                        "{CHILD_NULLS} of type {} contains nulls not present in parent",
                        field.data_type()
                    )));
                }
                rebuilt = rebuilt.into_builder().nulls(None).build()?;
            }
        }
        children.push(rebuilt);
    }
    data.clone()
        .into_builder()
        .data_type(strict.clone())
        .child_data(children)
        .build()
}

pub(super) fn restore(batch: &RecordBatch, strict: &SchemaRef) -> Result<RecordBatch, ArrowError> {
    let columns = batch
        .columns()
        .iter()
        .zip(strict.fields())
        .map(|(column, field)| restored(&column.to_data(), field.data_type(), None).map(make_array))
        .collect::<Result<Vec<_>, _>>()?;
    RecordBatch::try_new(strict.clone(), columns)
}
