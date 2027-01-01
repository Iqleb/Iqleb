use std::fs::File;
use std::path::Path;

use parquet::basic::Type as PhysicalType;
use parquet::file::metadata::ParquetMetaData;

use super::footer::read_footer_region;
use super::protocol::{
    skip_value, struct_fields, struct_list, SliceProtocol, TType, WireResult, MAX_SKIP_DEPTH,
};
use crate::{Detail, IqlebError, Ours};

fn wire_type(physical_type: PhysicalType) -> i32 {
    match physical_type {
        PhysicalType::BOOLEAN => 0,
        PhysicalType::INT32 => 1,
        PhysicalType::INT64 => 2,
        PhysicalType::INT96 => 3,
        PhysicalType::FLOAT => 4,
        PhysicalType::DOUBLE => 5,
        PhysicalType::BYTE_ARRAY => 6,
        PhysicalType::FIXED_LEN_BYTE_ARRAY => 7,
    }
}

struct Declared {
    physical_type: Option<i32>,
    path: Option<(usize, usize)>,
}

fn path_matches(region: &[u8], (start, end): (usize, usize), expected: &[String]) -> bool {
    let Some(list) = region.get(start..end) else {
        return false;
    };
    let mut protocol = SliceProtocol::new(list);
    let Ok((_, count)) = protocol.read_list_set_begin() else {
        return false;
    };
    usize::try_from(count) == Ok(expected.len())
        && expected.iter().all(|part| {
            protocol
                .read_bytes()
                .is_ok_and(|bytes| bytes == part.as_bytes())
        })
}

fn chunk_types(metadata: &[u8]) -> WireResult<Vec<Vec<Option<Declared>>>> {
    let total = metadata.len();
    let mut protocol = SliceProtocol::new(metadata);
    let groups = struct_fields(&mut protocol, |protocol, wire, id| {
        if id != 4 || wire != TType::List {
            return Ok(None);
        }
        struct_list(protocol, |protocol| {
            let columns = struct_fields(protocol, |protocol, wire, id| {
                if id != 1 || wire != TType::List {
                    return Ok(None);
                }
                struct_list(protocol, |protocol| {
                    struct_fields(protocol, |protocol, wire, id| {
                        if id != 3 || wire != TType::Struct {
                            return Ok(None);
                        }
                        let mut declared = Declared {
                            physical_type: None,
                            path: None,
                        };
                        struct_fields(protocol, |protocol, wire, id| match (id, wire) {
                            (1, TType::I32) => {
                                declared.physical_type = Some(protocol.read_i32()?);
                                Ok(Some(()))
                            }
                            (3, TType::List) => {
                                let start = total - protocol.buf.len();
                                skip_value(protocol, wire, MAX_SKIP_DEPTH)?;
                                declared.path = Some((start, total - protocol.buf.len()));
                                Ok(Some(()))
                            }
                            _ => Ok(None),
                        })?;
                        Ok(Some(declared))
                    })
                })
                .map(Some)
            })?;
            Ok(columns.unwrap_or_default())
        })
        .map(Some)
    })?;
    Ok(groups.unwrap_or_default())
}

pub(crate) fn check_chunk_agreement(
    path: &Path,
    file: &mut File,
    metadata: &ParquetMetaData,
) -> Result<(), IqlebError> {
    let damaged = || IqlebError::InvalidData {
        path: path.display().to_string(),
        expected: Detail::name("Parquet"),
        detail: Detail::ours(Ours::ParquetFooterDamaged),
    };
    let Some(region) = read_footer_region(file) else {
        return Ok(());
    };
    let declared = chunk_types(&region).map_err(|_| damaged())?;
    let mut total_rows = 0i64;
    for (group, declared) in metadata.row_groups().iter().zip(&declared) {
        let rows = group.num_rows();
        if rows < 0 {
            return Err(damaged());
        }
        total_rows = total_rows.saturating_add(rows);
        for (column, declared) in group.columns().iter().zip(declared) {
            let values = column.num_values();
            let nested = column.column_descr().max_rep_level() > 0;
            if values > 0 && column.compressed_size() == 0 {
                return Err(IqlebError::InvalidData {
                    path: path.display().to_string(),
                    expected: Detail::name("Parquet"),
                    detail: Detail::ours(Ours::ParquetDataPageDamaged),
                });
            }
            let Some(declared) = declared else {
                return Err(damaged());
            };
            if declared.physical_type != Some(wire_type(column.column_type()))
                || declared.path.is_some_and(|range| {
                    !path_matches(&region, range, column.column_path().parts())
                })
                || values < rows
                || (!nested && values != rows)
            {
                return Err(damaged());
            }
        }
    }
    if total_rows != metadata.file_metadata().num_rows() {
        return Err(damaged());
    }
    Ok(())
}
