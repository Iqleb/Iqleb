use parquet::basic::{ConvertedType, Repetition};
use parquet::errors::ParquetError;
use parquet::file::metadata::{FileMetaData, ParquetMetaData};
use parquet::schema::types::{SchemaDescriptor, Type, TypePtr};
use std::path::Path;
use std::sync::Arc;

use crate::{Detail, IqlebError};

fn is_repeated_group(field: &Type, annotation: ConvertedType) -> bool {
    let info = field.get_basic_info();
    field.is_group()
        && info.has_repetition()
        && info.repetition() == Repetition::REPEATED
        && info.converted_type() == annotation
}

fn has_single_repeated_child(field: &Type) -> bool {
    matches!(field.get_fields(), [only] if only.get_basic_info().has_repetition()
        && only.get_basic_info().repetition() == Repetition::REPEATED)
}

fn is_repeated_map(field: &Type) -> bool {
    is_repeated_group(field, ConvertedType::MAP) && has_single_repeated_child(field)
}

fn is_repeated_list(field: &Type) -> bool {
    is_repeated_group(field, ConvertedType::LIST) && has_single_repeated_child(field)
}

fn encloses_repeated_list(field: &Type) -> bool {
    is_repeated_list(field) && is_repeated_group(&field.get_fields()[0], ConvertedType::LIST)
}

fn repaired(
    path: &Path,
    field: &TypePtr,
    column: &str,
    list_element: bool,
    inside_list: bool,
) -> Result<TypePtr, IqlebError> {
    if field.is_primitive() {
        return Ok(field.clone());
    }
    let info = field.get_basic_info();
    let repeated_map = is_repeated_map(field);
    let repeated_list =
        list_element && is_repeated_list(field) && (inside_list || encloses_repeated_list(field));
    let wrapped = (list_element && repeated_map) || repeated_list;
    let refused = if repeated_map && !list_element {
        Some("repeated MAP")
    } else if is_repeated_group(field, ConvertedType::LIST)
        && !repeated_list
        && (!list_element || inside_list)
    {
        Some("repeated LIST")
    } else {
        None
    };
    if let Some(datatype) = refused {
        return Err(IqlebError::UnsupportedParquetColumn {
            column: column.to_string(),
            datatype: datatype.to_string(),
        });
    }
    let only_child = info.converted_type() == ConvertedType::LIST && field.get_fields().len() == 1;
    let fields = field
        .get_fields()
        .iter()
        .map(|child| repaired(path, child, column, only_child, repeated_list))
        .collect::<Result<Vec<_>, _>>()?;
    if !wrapped
        && fields
            .iter()
            .zip(field.get_fields())
            .all(|(new, old)| Arc::ptr_eq(new, old))
    {
        return Ok(field.clone());
    }
    let invalid = |e| IqlebError::InvalidData {
        path: path.display().to_string(),
        expected: Detail::name("Parquet"),
        detail: Detail::foreign(e),
    };
    let mut group = Type::group_type_builder(info.name())
        .with_fields(fields)
        .with_converted_type(info.converted_type())
        .with_logical_type(info.logical_type_ref().cloned())
        .with_id(info.has_id().then(|| info.id()));
    if info.has_repetition() {
        group = group.with_repetition(if wrapped {
            Repetition::REQUIRED
        } else {
            info.repetition()
        });
    }
    let group = Arc::new(group.build().map_err(invalid)?);
    if !wrapped {
        return Ok(group);
    }
    Type::group_type_builder("list")
        .with_repetition(Repetition::REPEATED)
        .with_fields(vec![group])
        .build()
        .map(Arc::new)
        .map_err(invalid)
}

pub(super) fn with_list_element_maps(
    path: &Path,
    metadata: ParquetMetaData,
) -> Result<ParquetMetaData, IqlebError> {
    let footer = metadata.file_metadata();
    let root = footer.schema_descr().root_schema_ptr();
    let fields = root
        .get_fields()
        .iter()
        .map(|field| repaired(path, field, field.name(), false, false))
        .collect::<Result<Vec<_>, _>>()?;
    if fields
        .iter()
        .zip(root.get_fields())
        .all(|(new, old)| Arc::ptr_eq(new, old))
    {
        return Ok(metadata);
    }
    with_root_fields(metadata, fields).map_err(|e| IqlebError::InvalidData {
        path: path.display().to_string(),
        expected: Detail::name("Parquet"),
        detail: Detail::foreign(e),
    })
}

pub(super) fn with_root_fields(
    metadata: ParquetMetaData,
    fields: Vec<TypePtr>,
) -> Result<ParquetMetaData, ParquetError> {
    let footer = metadata.file_metadata();
    let root = Type::group_type_builder(footer.schema_descr().root_schema().name())
        .with_fields(fields)
        .build()?;
    let footer = FileMetaData::new(
        footer.version(),
        footer.num_rows(),
        footer.created_by().map(str::to_string),
        footer.key_value_metadata().cloned(),
        Arc::new(SchemaDescriptor::new(Arc::new(root))),
        footer.column_orders().cloned(),
    );
    Ok(ParquetMetaData::new(
        footer,
        metadata.into_builder().take_row_groups(),
    ))
}
