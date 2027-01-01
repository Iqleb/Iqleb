use arrow::array::{
    new_empty_array, Array, ArrayRef, AsArray, ListArray, MapArray, RecordBatch, StringArray,
    StructArray,
};
use arrow::buffer::NullBuffer;
use arrow::datatypes::{DataType, Field, Fields, Schema};
use std::path::Path;
use std::sync::Arc;

use crate::note::{listed, quoted};
use crate::read::BatchSource;
use crate::{Detail, IqlebError, Note, NoteDetail, NoteKind};

pub(super) fn empty_struct_note(columns: &[String]) -> Option<Note> {
    if columns.is_empty() {
        return None;
    }
    let word = if columns.len() == 1 {
        "column"
    } else {
        "columns"
    };
    let list = listed(columns.iter().map(|c| quoted(c)), ", ");
    Some(Note::new(
        format!(
            "Wrote empty objects ({{}}) in {word} {list} as JSON text — Parquet can't store an \
             object with no fields."
        ),
        NoteDetail {
            columns: columns.to_vec(),
            ..NoteDetail::new(NoteKind::EmptyObjects)
        },
    ))
}

pub(super) fn empty_structs_as_text(
    source: BatchSource,
    path: &Path,
) -> (BatchSource, Vec<String>) {
    let mut columns = Vec::new();
    let fields: Vec<Field> = source
        .schema
        .fields()
        .iter()
        .map(|field| {
            let empty = new_empty_array(field.data_type());
            retyped(
                field,
                &empty_structs_to_text(&empty, field.name(), &mut columns),
            )
        })
        .collect();
    if columns.is_empty() {
        return (source, columns);
    }
    let schema = Arc::new(Schema::new_with_metadata(
        fields,
        source.schema.metadata().clone(),
    ));
    let schema_for_iter = schema.clone();
    let path = path.to_path_buf();
    let batches = source.batches.map(move |batch| {
        batch.and_then(|batch| {
            let arrays = batch
                .columns()
                .iter()
                .zip(schema_for_iter.fields())
                .map(|(array, field)| empty_structs_to_text(array, field.name(), &mut Vec::new()))
                .collect();
            RecordBatch::try_new(schema_for_iter.clone(), arrays)
                .map_err(|e| compat_failed(&path, e.to_string()))
        })
    });
    let source = BatchSource {
        schema,
        batches: Box::new(batches),
        ..source
    };
    (source, columns)
}

fn empty_structs_to_text(array: &ArrayRef, column: &str, columns: &mut Vec<String>) -> ArrayRef {
    match array.data_type() {
        DataType::Struct(fields) if fields.is_empty() => {
            if !columns.iter().any(|c| c == column) {
                columns.push(column.to_string());
            }
            Arc::new(StringArray::from_iter(
                (0..array.len()).map(|row| array.is_valid(row).then_some("{}")),
            ))
        }
        DataType::Struct(_) => {
            let (fields, children, nulls) = array.as_struct().clone().into_parts();
            let children = fields
                .iter()
                .zip(&children)
                .map(|(field, child)| {
                    empty_structs_to_text(child, &format!("{column}.{}", field.name()), columns)
                })
                .collect();
            Arc::new(retyped_struct(&fields, children, nulls))
        }
        DataType::List(_) => {
            let (field, offsets, values, nulls) = array.as_list::<i32>().clone().into_parts();
            let values = empty_structs_to_text(&values, column, columns);
            let field = Arc::new(retyped(&field, &values));
            Arc::new(ListArray::new(field, offsets, values, nulls))
        }
        DataType::Map(_, _) => {
            let (field, offsets, entries, nulls, ordered) = array.as_map().clone().into_parts();
            let (fields, children, entry_nulls) = entries.into_parts();
            let children = children
                .iter()
                .map(|child| empty_structs_to_text(child, column, columns))
                .collect();
            let entries = retyped_struct(&fields, children, entry_nulls);
            let field = Arc::new(retyped(&field, &entries));
            Arc::new(MapArray::new(field, offsets, entries, nulls, ordered))
        }
        _ => array.clone(),
    }
}

fn retyped_struct(
    fields: &Fields,
    children: Vec<ArrayRef>,
    nulls: Option<NullBuffer>,
) -> StructArray {
    let fields: Fields = fields
        .iter()
        .zip(&children)
        .map(|(field, child)| retyped(field, child))
        .collect();
    StructArray::new(fields, children, nulls)
}

fn retyped(field: &Field, array: &dyn Array) -> Field {
    field.clone().with_data_type(array.data_type().clone())
}

fn compat_failed(path: &Path, message: String) -> IqlebError {
    IqlebError::ReadFailed {
        path: path.display().to_string(),
        detail: Detail::foreign(message),
    }
}
