use std::fs::File;
use std::ops::Range;

use parquet::file::metadata::{ParquetMetaData, ParquetMetaDataReader};

use super::footer::read_footer_region;
use super::protocol::{skip_value, SliceProtocol, TType, WireResult, MAX_SKIP_DEPTH};

const MAX_DECODED_ROW_GROUPS: usize = 32_768;

#[cfg(test)]
thread_local! {
    pub(super) static FOOTER_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(super) struct RowGroupList {
    pub(super) field_end: usize,
    pub(super) list_end: usize,
    pub(super) elements: Vec<Range<usize>>,
    leading: [Option<Range<usize>>; 3],
}

pub(super) fn row_group_list(metadata: &[u8]) -> WireResult<Option<RowGroupList>> {
    let mut protocol = SliceProtocol::new(metadata);
    let offset = |protocol: &SliceProtocol| metadata.len() - protocol.buf.len();
    protocol.read_struct_begin();
    let mut leading = [None, None, None];
    loop {
        let (wire, id) = protocol.read_field_begin()?;
        if wire == TType::Stop {
            return Ok(None);
        }
        if id != 4 || wire != TType::List {
            let start = offset(&protocol);
            skip_value(&mut protocol, wire, MAX_SKIP_DEPTH)?;
            let expected = [TType::I32, TType::List, TType::I64];
            if (1..=3).contains(&id) && wire == expected[id as usize - 1] {
                leading[id as usize - 1] = Some(start..offset(&protocol));
            }
            continue;
        }
        let field_end = offset(&protocol);
        let (element_wire, count) = protocol.read_list_set_begin()?;
        if count > 0 && element_wire != TType::Struct {
            return Ok(None);
        }
        let mut elements = Vec::new();
        for _ in 0..count {
            let start = offset(&protocol);
            skip_value(&mut protocol, TType::Struct, MAX_SKIP_DEPTH)?;
            elements.push(start..offset(&protocol));
        }
        return Ok(Some(RowGroupList {
            field_end,
            list_end: offset(&protocol),
            elements,
            leading,
        }));
    }
}

fn push_row_group_list(footer: &mut Vec<u8>, metadata: &[u8], elements: &[Range<usize>]) {
    if elements.len() < 15 {
        footer.push((elements.len() as u8) << 4 | 0x0C);
    } else {
        footer.push(0xFC);
        let mut count = elements.len();
        while count >= 0x80 {
            footer.push((count & 0x7F) as u8 | 0x80);
            count >>= 7;
        }
        footer.push(count as u8);
    }
    for element in elements {
        footer.extend_from_slice(&metadata[element.clone()]);
    }
}

pub(super) fn footer_with_row_groups(
    metadata: &[u8],
    list: &RowGroupList,
    elements: &[Range<usize>],
) -> Vec<u8> {
    let mut footer = metadata[..list.field_end].to_vec();
    push_row_group_list(&mut footer, metadata, elements);
    footer.extend_from_slice(&metadata[list.list_end..]);
    footer
}

fn footer_with_only_row_groups(
    metadata: &[u8],
    list: &RowGroupList,
    elements: &[Range<usize>],
) -> Vec<u8> {
    let mut footer = Vec::new();
    for (index, wire) in [0x05u8, 0x09, 0x06].into_iter().enumerate() {
        if let Some(value) = &list.leading[index] {
            footer.extend_from_slice(&[wire, (index as u8 + 1) << 1]);
            footer.extend_from_slice(&metadata[value.clone()]);
        }
    }
    footer.extend_from_slice(&[0x09, 0x08]);
    push_row_group_list(&mut footer, metadata, elements);
    footer.push(0);
    footer
}

pub(crate) fn decode_oversized_footer(
    file: &mut File,
) -> Option<parquet::errors::Result<ParquetMetaData>> {
    let metadata = read_footer_region(file)?;
    let list = row_group_list(&metadata).ok()??;
    if list.elements.len() <= MAX_DECODED_ROW_GROUPS {
        return None;
    }
    Some((|| {
        let mut file_metadata = None;
        let mut row_groups = Vec::new();
        for chunk in list.elements.chunks(MAX_DECODED_ROW_GROUPS) {
            let footer = if file_metadata.is_none() {
                footer_with_row_groups(&metadata, &list, chunk)
            } else {
                footer_with_only_row_groups(&metadata, &list, chunk)
            };
            #[cfg(test)]
            FOOTER_STEPS.with(|steps| steps.set(steps.get() + footer.len()));
            let part = ParquetMetaDataReader::decode_metadata(&footer)?;
            file_metadata.get_or_insert_with(|| part.file_metadata().clone());
            row_groups.extend(part.into_builder().take_row_groups());
        }
        Ok(ParquetMetaData::new(file_metadata.unwrap(), row_groups))
    })())
}
