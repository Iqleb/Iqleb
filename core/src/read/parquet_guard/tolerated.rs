use std::fs::File;
use std::ops::Range;

use parquet::file::metadata::{ParquetMetaData, ParquetMetaDataReader};

use super::footer::read_footer_region;
use super::protocol::{
    skip_value, struct_fields, struct_list, SliceProtocol, TType, WireResult, MAX_SKIP_DEPTH,
};

const MAX_PREALLOCATED_BYTES: usize = 1 << 20;

const UUID_VARIANT: i16 = 14;
const EMPTY_LIST_HEADER: u8 = 0;
const STRUCT_LIST_HEADER: u8 = 0x0C;
const STRUCT_LIST_FIELDS: [i16; 2] = [4, 5];

struct Edit {
    range: Range<usize>,
    bytes: Vec<u8>,
}

fn position(metadata: &[u8], protocol: &SliceProtocol<'_>) -> usize {
    metadata.len() - protocol.buf.len()
}

fn column_meta_edits(metadata: &[u8], protocol: &mut SliceProtocol<'_>) -> WireResult<Vec<Edit>> {
    let mut edits = Vec::new();
    protocol.read_struct_begin();
    loop {
        let start = position(metadata, protocol);
        let (wire, id) = protocol.read_field_begin()?;
        if wire == TType::Stop {
            break;
        }
        let value = position(metadata, protocol);
        skip_value(protocol, wire, MAX_SKIP_DEPTH)?;
        if id == 15 && wire == TType::List {
            let mut bytes = metadata[start..value].to_vec();
            bytes[0] = bytes[0] & 0xF0 | 0x05;
            bytes.push(0);
            edits.push(Edit {
                range: start..position(metadata, protocol),
                bytes,
            });
        }
    }
    protocol.read_struct_end();
    Ok(edits)
}

fn schema_element_edits(
    metadata: &[u8],
    protocol: &mut SliceProtocol<'_>,
) -> WireResult<Vec<Edit>> {
    let mut edits = Vec::new();
    protocol.read_struct_begin();
    loop {
        let start = position(metadata, protocol);
        let (wire, id) = protocol.read_field_begin()?;
        if wire == TType::Stop {
            break;
        }
        let mut union = SliceProtocol::new(protocol.buf);
        skip_value(protocol, wire, MAX_SKIP_DEPTH)?;
        if id == 10 && wire == TType::Struct && protocol.buf.first() == Some(&0) {
            union.read_struct_begin();
            if union.read_field_begin()?.1 == UUID_VARIANT {
                edits.push(Edit {
                    range: start..position(metadata, protocol),
                    bytes: Vec::new(),
                });
            }
        }
    }
    protocol.read_struct_end();
    Ok(edits)
}

fn tolerated_edits(metadata: &[u8]) -> WireResult<Vec<Edit>> {
    let mut edits = Vec::new();
    let mut protocol = SliceProtocol::new(metadata);
    struct_fields(&mut protocol, |protocol, wire, id| {
        if id == 2 && wire == TType::List {
            let elements = struct_list(protocol, |protocol| {
                schema_element_edits(metadata, protocol)
            })?;
            edits.extend(elements.into_iter().flatten());
            return Ok(Some(()));
        }
        if wire == TType::List
            && STRUCT_LIST_FIELDS.contains(&id)
            && protocol.buf.first() == Some(&EMPTY_LIST_HEADER)
        {
            let start = position(metadata, protocol);
            skip_value(protocol, wire, MAX_SKIP_DEPTH)?;
            edits.push(Edit {
                range: start..start + 1,
                bytes: vec![STRUCT_LIST_HEADER],
            });
            return Ok(Some(()));
        }
        if id != 4 || wire != TType::List {
            return Ok(None);
        }
        let groups = struct_list(protocol, |protocol| {
            struct_fields(protocol, |protocol, wire, id| {
                if id != 1 || wire != TType::List {
                    return Ok(None);
                }
                let chunks = struct_list(protocol, |protocol| {
                    struct_fields(protocol, |protocol, wire, id| {
                        if id != 3 || wire != TType::Struct {
                            return Ok(None);
                        }
                        column_meta_edits(metadata, protocol).map(Some)
                    })
                })?;
                Ok(Some(
                    chunks.into_iter().flatten().flatten().collect::<Vec<_>>(),
                ))
            })
        })?;
        edits.extend(groups.into_iter().flatten().flatten());
        Ok(Some(()))
    })?;
    Ok(edits)
}

pub(crate) fn decode_tolerated_footer(
    file: &mut File,
) -> Option<parquet::errors::Result<ParquetMetaData>> {
    let metadata = read_footer_region(file)?;
    let edits = tolerated_edits(&metadata)
        .ok()
        .filter(|edits| !edits.is_empty())?;
    let mut footer = Vec::with_capacity(metadata.len().min(MAX_PREALLOCATED_BYTES));
    let mut copied = 0;
    for edit in edits {
        footer.extend_from_slice(&metadata[copied..edit.range.start]);
        footer.extend_from_slice(&edit.bytes);
        copied = edit.range.end;
    }
    footer.extend_from_slice(&metadata[copied..]);
    Some(ParquetMetaDataReader::decode_metadata(&footer))
}
