use arrow::datatypes::{DataType, Field, FieldRef, Fields, Schema, TimeUnit};
use parquet::arrow::arrow_reader::{ArrowReaderMetadata, ArrowReaderOptions};
use parquet::arrow::ARROW_SCHEMA_META_KEY;
use parquet::basic::Type as PhysicalType;
use parquet::errors::ParquetError;
use parquet::file::metadata::FileMetaData;
use std::sync::Arc;

use super::dictionaries::plain_field;

fn has_arrow_schema(file: &FileMetaData) -> bool {
    file.key_value_metadata().is_some_and(|entries| {
        entries
            .iter()
            .any(|entry| entry.key == ARROW_SCHEMA_META_KEY && entry.value.is_some())
    })
}

fn with_fields(
    metadata: &ArrowReaderMetadata,
    fields: Fields,
) -> Result<ArrowReaderMetadata, ParquetError> {
    let schema = Schema::new_with_metadata(fields, metadata.schema().metadata().clone());
    ArrowReaderMetadata::try_new(
        metadata.metadata().clone(),
        ArrowReaderOptions::new().with_schema(Arc::new(schema)),
    )
}

pub(super) fn int96_as_micros(metadata: ArrowReaderMetadata) -> ArrowReaderMetadata {
    let file = metadata.metadata().file_metadata();
    let columns = file.schema_descr().columns();
    if has_arrow_schema(file)
        || !columns
            .iter()
            .any(|column| column.physical_type() == PhysicalType::INT96)
    {
        return metadata;
    }
    let mut leaves = columns.iter().map(|column| column.physical_type());
    let fields: Fields = metadata
        .schema()
        .fields()
        .iter()
        .map(|field| with_int96_micros(field, &mut leaves))
        .collect();
    with_fields(&metadata, fields).unwrap_or(metadata)
}

pub(super) fn has_zero_width_list(data_type: &DataType) -> bool {
    match data_type {
        DataType::FixedSizeList(_, 0) => true,
        DataType::Struct(fields) => fields
            .iter()
            .any(|field| has_zero_width_list(field.data_type())),
        DataType::List(item)
        | DataType::LargeList(item)
        | DataType::FixedSizeList(item, _)
        | DataType::Map(item, _) => has_zero_width_list(item.data_type()),
        _ => false,
    }
}

pub(super) fn without_dictionaries(metadata: ArrowReaderMetadata) -> ArrowReaderMetadata {
    let fields: Fields = metadata.schema().fields().iter().map(plain_field).collect();
    if &fields == metadata.schema().fields() {
        return metadata;
    }
    with_fields(&metadata, fields).unwrap_or(metadata)
}

fn with_int96_micros(
    field: &FieldRef,
    leaves: &mut impl Iterator<Item = PhysicalType>,
) -> FieldRef {
    let data_type = match field.data_type() {
        DataType::Struct(fields) => DataType::Struct(
            fields
                .iter()
                .map(|field| with_int96_micros(field, leaves))
                .collect(),
        ),
        DataType::List(item) => DataType::List(with_int96_micros(item, leaves)),
        DataType::Map(entries, sorted) => {
            DataType::Map(with_int96_micros(entries, leaves), *sorted)
        }
        leaf => match (leaves.next(), leaf) {
            (Some(PhysicalType::INT96), DataType::Timestamp(TimeUnit::Nanosecond, None)) => {
                DataType::Timestamp(TimeUnit::Microsecond, None)
            }
            _ => leaf.clone(),
        },
    };
    Arc::new(field.as_ref().clone().with_data_type(data_type))
}

fn recorded_bytes(file: &FileMetaData) -> Option<Option<Vec<u8>>> {
    let value = file
        .key_value_metadata()?
        .iter()
        .find(|entry| entry.key == ARROW_SCHEMA_META_KEY)?
        .value
        .as_deref()?;
    Some(crate::binary::decode(value))
}

fn schema_message(bytes: &[u8]) -> &[u8] {
    match bytes.strip_prefix(&[0xff; 4]) {
        Some(rest) if bytes.len() > 8 => &rest[4..],
        _ => bytes,
    }
}

pub(super) fn recorded_schema(file: &FileMetaData) -> Option<Option<Schema>> {
    Some(recorded_bytes(file)?.and_then(|bytes| {
        let message = arrow::ipc::root_as_message(schema_message(&bytes)).ok()?;
        Some(arrow::ipc::convert::fb_to_schema(
            message.header_as_schema()?,
        ))
    }))
}

pub(super) fn wide_integer(file: &FileMetaData) -> Option<(String, i32)> {
    let bytes = recorded_bytes(file)??;
    let message = arrow::ipc::root_as_message(schema_message(&bytes)).ok()?;
    message
        .header_as_schema()?
        .fields()?
        .iter()
        .find_map(wide_integer_in)
}

fn wide_integer_in(field: arrow::ipc::Field<'_>) -> Option<(String, i32)> {
    let name = field.name().unwrap_or_default();
    if let Some(int) = field.type_as_int().filter(|int| int.bitWidth() > 64) {
        return Some((name.to_owned(), int.bitWidth()));
    }
    let (child, bits) = field.children()?.iter().find_map(wide_integer_in)?;
    let column = if field.type_type() == arrow::ipc::Type::Struct_ {
        format!("{name}.{child}")
    } else {
        name.to_owned()
    };
    Some((column, bits))
}

fn trusted_leaf(plain: &DataType, hinted: &DataType, physical: Option<PhysicalType>) -> bool {
    use DataType::*;
    match (plain, hinted) {
        (Utf8, LargeUtf8 | Utf8View) | (Binary, LargeBinary | BinaryView) => true,
        (Int64, Timestamp(_, _) | Duration(_) | Date64) | (Int32, Time32(_)) => true,
        (Timestamp(TimeUnit::Nanosecond, None), Timestamp(_, _))
            if physical == Some(PhysicalType::INT96) =>
        {
            true
        }
        (Timestamp(from, _), Timestamp(to, Some(_))) => from == to,
        (Date32, Date64) => true,
        (Decimal128(_, _), Decimal32(_, _) | Decimal64(_, _) | Decimal256(_, _)) => true,
        (Interval(_), Interval(_)) => true,
        _ => false,
    }
}

fn without_dictionary_hint(hinted: &DataType) -> &DataType {
    match hinted {
        DataType::Dictionary(_, value) => without_dictionary_hint(value),
        other => other,
    }
}

fn trusted_field(
    plain: &FieldRef,
    hinted: Option<&FieldRef>,
    leaves: &mut impl Iterator<Item = PhysicalType>,
) -> FieldRef {
    let data_type = trusted_type(
        plain.data_type(),
        hinted.map(|hinted| hinted.data_type()),
        leaves,
    );
    match hinted {
        Some(hinted) if &data_type == hinted.data_type() => hinted.clone(),
        Some(hinted) => Arc::new(hinted.as_ref().clone().with_data_type(data_type)),
        None => Arc::new(plain.as_ref().clone().with_data_type(data_type)),
    }
}

fn trusted_type(
    plain: &DataType,
    hinted: Option<&DataType>,
    leaves: &mut impl Iterator<Item = PhysicalType>,
) -> DataType {
    use DataType::*;
    let hinted = hinted.map(without_dictionary_hint);
    match plain {
        Struct(plain) => {
            let hinted = match hinted {
                Some(Struct(hinted)) if hinted.len() == plain.len() => Some(hinted),
                _ => None,
            };
            Struct(
                plain
                    .iter()
                    .enumerate()
                    .map(|(index, plain)| {
                        trusted_field(plain, hinted.map(|hinted| &hinted[index]), leaves)
                    })
                    .collect(),
            )
        }
        List(plain) => {
            let item = match hinted {
                Some(
                    List(item)
                    | LargeList(item)
                    | FixedSizeList(item, _)
                    | ListView(item)
                    | LargeListView(item),
                ) => Some(item),
                _ => None,
            };
            let item = trusted_field(plain, item, leaves);
            match hinted {
                Some(LargeList(_)) => LargeList(item),
                Some(ListView(_)) => ListView(item),
                Some(LargeListView(_)) => LargeListView(item),
                _ => List(item),
            }
        }
        Map(plain, _) => {
            let (entries, sorted) = match hinted {
                Some(Map(entries, sorted)) => (Some(entries), *sorted),
                _ => (None, false),
            };
            Map(trusted_field(plain, entries, leaves), sorted)
        }
        leaf => {
            let physical = leaves.next();
            match hinted {
                Some(hinted) if trusted_leaf(leaf, hinted, physical) => hinted.clone(),
                _ => leaf.clone(),
            }
        }
    }
}

pub(super) fn trusted_hints(metadata: ArrowReaderMetadata) -> ArrowReaderMetadata {
    if !has_arrow_schema(metadata.metadata().file_metadata()) {
        return metadata;
    }
    let Ok(plain) = ArrowReaderMetadata::try_new(
        metadata.metadata().clone(),
        ArrowReaderOptions::new().with_skip_arrow_metadata(true),
    ) else {
        return metadata;
    };
    if plain.schema().fields().len() != metadata.schema().fields().len()
        || metadata
            .schema()
            .fields()
            .iter()
            .any(|field| has_zero_width_list(field.data_type()))
    {
        return metadata;
    }
    let mut leaves = plain
        .metadata()
        .file_metadata()
        .schema_descr()
        .columns()
        .iter()
        .map(|column| column.physical_type());
    let fields: Fields = plain
        .schema()
        .fields()
        .iter()
        .zip(metadata.schema().fields().iter())
        .map(|(plain, hinted)| trusted_field(plain, Some(hinted), &mut leaves))
        .collect();
    if &fields == metadata.schema().fields() {
        return metadata;
    }
    with_fields(&metadata, fields).unwrap_or(metadata)
}

fn with_child(field: &Field, hint: impl Fn(&DataType) -> Option<DataType>) -> Option<FieldRef> {
    hint(field.data_type()).map(|data_type| Arc::new(field.clone().with_data_type(data_type)))
}

fn hinted_type(data_type: &DataType) -> Option<DataType> {
    match data_type {
        DataType::Utf8 | DataType::LargeUtf8 | DataType::Binary | DataType::LargeBinary => Some(
            DataType::Dictionary(Box::new(DataType::Int32), Box::new(data_type.clone())),
        ),
        DataType::Struct(fields) => {
            let hinted: Vec<Option<FieldRef>> = fields
                .iter()
                .map(|field| with_child(field, hinted_type))
                .collect();
            hinted.iter().any(Option::is_some).then(|| {
                DataType::Struct(
                    fields
                        .iter()
                        .zip(hinted)
                        .map(|(field, hinted)| hinted.unwrap_or_else(|| field.clone()))
                        .collect(),
                )
            })
        }
        DataType::List(field) => with_child(field, hinted_type).map(DataType::List),
        DataType::LargeList(field) => with_child(field, hinted_type).map(DataType::LargeList),
        DataType::FixedSizeList(field, size) => {
            with_child(field, hinted_type).map(|field| DataType::FixedSizeList(field, *size))
        }
        DataType::Map(field, sorted) => {
            with_child(field, hinted_type).map(|field| DataType::Map(field, *sorted))
        }
        _ => None,
    }
}

pub(super) fn dictionary_hinted(metadata: &ArrowReaderMetadata) -> Option<ArrowReaderMetadata> {
    let mut hinted = false;
    let fields: Fields = metadata
        .schema()
        .fields()
        .iter()
        .map(|field| match with_child(field, hinted_type) {
            Some(field) => {
                hinted = true;
                field
            }
            None => field.clone(),
        })
        .collect();
    if !hinted {
        return None;
    }
    with_fields(metadata, fields).ok()
}
