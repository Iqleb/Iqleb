use crate::format::InputFormat;
use crate::types::check_duplicate_fields;
use arrow::array::{new_null_array, Array, ArrayRef, AsArray, RecordBatch, StructArray};
use arrow::datatypes::{DataType, Field, FieldRef, Fields, Schema, SchemaRef};
use arrow::error::ArrowError;
use parquet::basic::{ConvertedType, Repetition};
use parquet::schema::types::Type;
use std::sync::Arc;

const MAX_PREALLOCATED_COLUMNS: usize = 16 * 1024;

fn has_leaf(node: &Type) -> bool {
    !node.is_group() || node.get_fields().iter().any(|child| has_leaf(child))
}

fn contains_empty_group(node: &Type) -> bool {
    node.is_group()
        && (!has_leaf(node)
            || node
                .get_fields()
                .iter()
                .any(|child| contains_empty_group(child)))
}

fn empty_shape(node: &Type) -> Option<DataType> {
    let info = node.get_basic_info();
    if !node.is_group()
        || info.converted_type() != ConvertedType::NONE
        || info.logical_type_ref().is_some()
        || info.repetition() == Repetition::REPEATED
    {
        return None;
    }
    let fields = node
        .get_fields()
        .iter()
        .map(|child| empty_shape(child).map(|shape| Field::new(child.name(), shape, true)))
        .collect::<Option<Vec<_>>>()?;
    Some(DataType::Struct(fields.into()))
}

fn restore_field(
    field: &FieldRef,
    node: &Type,
    lost: &mut Vec<String>,
    path: &str,
    keep: bool,
) -> FieldRef {
    match field.data_type() {
        DataType::Struct(children) if node.is_group() => {
            let children = restore_fields(children, node.get_fields(), lost, path, keep);
            Arc::new(
                field
                    .as_ref()
                    .clone()
                    .with_data_type(DataType::Struct(children)),
            )
        }
        _ => {
            if contains_empty_group(node) {
                lost.push(path.to_owned());
            }
            field.clone()
        }
    }
}

fn restore_fields(
    fields: &Fields,
    nodes: &[Arc<Type>],
    lost: &mut Vec<String>,
    path: &str,
    keep: bool,
) -> Fields {
    let mut read = fields.iter().peekable();
    let mut restored = Vec::with_capacity(nodes.len().min(MAX_PREALLOCATED_COLUMNS));
    for node in nodes {
        let here = if path.is_empty() {
            node.name().to_owned()
        } else {
            format!("{path}.{}", node.name())
        };
        match read.next_if(|field| field.name() == node.name()) {
            Some(field) => restored.push(restore_field(field, node, lost, &here, keep)),
            None => match empty_shape(node).filter(|_| keep) {
                Some(shape) => restored.push(Arc::new(Field::new(node.name(), shape, true))),
                None => lost.push(here),
            },
        }
    }
    restored.into()
}

pub(super) fn restored_schema(schema: &SchemaRef, root: &Type) -> (SchemaRef, Vec<String>) {
    if !contains_empty_group(root) {
        return (schema.clone(), Vec::new());
    }
    let build = |keep: bool| {
        let mut lost = Vec::new();
        let fields = restore_fields(schema.fields(), root.get_fields(), &mut lost, "", keep);
        let built = Arc::new(Schema::new_with_metadata(fields, schema.metadata().clone()));
        (built, lost)
    };
    let (restored, lost) = build(true);
    let was_unique = check_duplicate_fields(schema.fields(), InputFormat::Parquet).is_ok();
    if was_unique && check_duplicate_fields(restored.fields(), InputFormat::Parquet).is_err() {
        return build(false);
    }
    (restored, lost)
}

type Columns = Vec<(FieldRef, ArrayRef)>;

fn restore_columns<'a>(
    target: &Fields,
    read: impl Iterator<Item = (FieldRef, ArrayRef)> + 'a,
    rows: usize,
) -> Columns {
    let mut read = read.peekable();
    target
        .iter()
        .map(
            |wanted| match read.next_if(|(field, _)| field.name() == wanted.name()) {
                Some((field, array)) => match (wanted.data_type(), array.data_type()) {
                    (DataType::Struct(inner), DataType::Struct(_))
                        if array.data_type() != wanted.data_type() =>
                    {
                        let parent = array.as_struct();
                        let children = restore_columns(
                            inner,
                            parent
                                .fields()
                                .iter()
                                .cloned()
                                .zip(parent.columns().iter().cloned()),
                            rows,
                        );
                        let (fields, arrays): (Vec<_>, Vec<_>) = children.into_iter().unzip();
                        let fields = Fields::from(fields);
                        let rebuilt: ArrayRef = Arc::new(StructArray::new(
                            fields.clone(),
                            arrays,
                            parent.nulls().cloned(),
                        ));
                        (
                            Arc::new(
                                field
                                    .as_ref()
                                    .clone()
                                    .with_data_type(DataType::Struct(fields)),
                            ),
                            rebuilt,
                        )
                    }
                    _ => (field, array),
                },
                None => (wanted.clone(), new_null_array(wanted.data_type(), rows)),
            },
        )
        .collect()
}

pub(super) fn restore_batch(
    batch: RecordBatch,
    target: &SchemaRef,
) -> Result<RecordBatch, ArrowError> {
    let rows = batch.num_rows();
    let metadata = batch.schema().metadata().clone();
    let schema = batch.schema();
    let read = schema
        .fields()
        .iter()
        .cloned()
        .zip(batch.columns().iter().cloned());
    let (fields, columns): (Vec<_>, Vec<_>) = restore_columns(target.fields(), read, rows)
        .into_iter()
        .unzip();
    RecordBatch::try_new_with_options(
        Arc::new(Schema::new_with_metadata(fields, metadata)),
        columns,
        &arrow::array::RecordBatchOptions::new().with_row_count(Some(rows)),
    )
}
