use std::collections::BTreeMap;

use super::text_clipping::TextClippingReadError as ReadError;

pub(super) const MAX_RSRC_BYTES: usize = 32 * 1024 * 1024;
const MAX_RSRC_TYPES: usize = 128;
const MAX_RSRC_ITEMS_PER_TYPE: usize = 128;

#[derive(Default)]
pub(super) struct ResourceForkContents {
    pub(super) entries: BTreeMap<[u8; 4], Vec<u8>>,
    pub(super) ignored_count: usize,
}

const KNOWN_OSTYPES: &[[u8; 4]] = &[*b"RTF ", *b"HTML", *b"utf8", *b"utxt", *b"TEXT"];

fn be_u16(bytes: &[u8], offset: usize) -> Option<u16> {
    let slice = bytes.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_be_bytes([slice[0], slice[1]]))
}

fn be_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice = bytes.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn be_u24(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice = bytes.get(offset..offset.checked_add(3)?)?;
    Some((u32::from(slice[0]) << 16) | (u32::from(slice[1]) << 8) | u32::from(slice[2]))
}

pub(super) fn parse_resource_fork(bytes: &[u8]) -> Result<ResourceForkContents, ReadError> {
    if bytes.len() > MAX_RSRC_BYTES {
        return Err(ReadError::LimitExceeded {
            resource: "resource fork bytes",
            limit: MAX_RSRC_BYTES,
        });
    }
    if bytes.len() < 16 {
        return Err(ReadError::Malformed("resource fork header truncated"));
    }
    let data_offset =
        usize::try_from(be_u32(bytes, 0).ok_or(ReadError::Malformed("bad data offset"))?)
            .map_err(|_| ReadError::Malformed("data offset overflow"))?;
    let map_offset =
        usize::try_from(be_u32(bytes, 4).ok_or(ReadError::Malformed("bad map offset"))?)
            .map_err(|_| ReadError::Malformed("map offset overflow"))?;
    let data_len =
        usize::try_from(be_u32(bytes, 8).ok_or(ReadError::Malformed("bad data length"))?)
            .map_err(|_| ReadError::Malformed("data length overflow"))?;
    let map_len = usize::try_from(be_u32(bytes, 12).ok_or(ReadError::Malformed("bad map length"))?)
        .map_err(|_| ReadError::Malformed("map length overflow"))?;

    let data_end = data_offset
        .checked_add(data_len)
        .filter(|&end| end <= bytes.len())
        .ok_or(ReadError::Malformed("resource data outside file"))?;
    let map_end = map_offset
        .checked_add(map_len)
        .filter(|&end| end <= bytes.len())
        .ok_or(ReadError::Malformed("resource map outside file"))?;
    if map_len < 28 {
        return Err(ReadError::Malformed("resource map header truncated"));
    }

    let type_list_rel = usize::from(
        be_u16(bytes, map_offset + 24).ok_or(ReadError::Malformed("missing type list offset"))?,
    );
    let type_list_start = map_offset
        .checked_add(type_list_rel)
        .filter(|&pos| pos <= map_end)
        .ok_or(ReadError::Malformed("type list outside map"))?;
    if type_list_start + 2 > map_end {
        return Ok(ResourceForkContents::default());
    }
    let raw_count =
        be_u16(bytes, type_list_start).ok_or(ReadError::Malformed("missing type count"))?;
    if raw_count == u16::MAX {
        return Ok(ResourceForkContents::default());
    }
    let type_count = usize::from(raw_count) + 1;
    if type_count > MAX_RSRC_TYPES {
        return Err(ReadError::LimitExceeded {
            resource: "resource types",
            limit: MAX_RSRC_TYPES,
        });
    }

    let mut out = ResourceForkContents::default();
    let mut total_extracted = 0usize;
    for index in 0..type_count {
        let entry_pos = type_list_start
            .checked_add(2 + index * 8)
            .filter(|&pos| pos + 8 <= map_end)
            .ok_or(ReadError::Malformed("truncated type entry"))?;
        let os_type = [
            bytes[entry_pos],
            bytes[entry_pos + 1],
            bytes[entry_pos + 2],
            bytes[entry_pos + 3],
        ];
        let item_count = usize::from(
            be_u16(bytes, entry_pos + 4).ok_or(ReadError::Malformed("missing item count"))?,
        ) + 1;
        if item_count > MAX_RSRC_ITEMS_PER_TYPE {
            return Err(ReadError::LimitExceeded {
                resource: "resource items",
                limit: MAX_RSRC_ITEMS_PER_TYPE,
            });
        }
        let ref_rel = usize::from(
            be_u16(bytes, entry_pos + 6).ok_or(ReadError::Malformed("missing ref list offset"))?,
        );
        if !KNOWN_OSTYPES.contains(&os_type) {
            if os_type != *b"drag" {
                out.ignored_count = out.ignored_count.saturating_add(item_count);
            }
            continue;
        }
        let ref_list_start = type_list_start
            .checked_add(ref_rel)
            .filter(|&pos| pos <= map_end)
            .ok_or(ReadError::Malformed("reference list outside map"))?;
        let ref_pos = ref_list_start;
        if ref_pos + 12 > map_end {
            return Err(ReadError::Malformed("truncated reference entry"));
        }
        let item_data_rel = usize::try_from(
            be_u24(bytes, ref_pos + 5).ok_or(ReadError::Malformed("missing item data offset"))?,
        )
        .map_err(|_| ReadError::Malformed("item data offset overflow"))?;
        let item_pos = data_offset
            .checked_add(item_data_rel)
            .filter(|&pos| pos + 4 <= data_end)
            .ok_or(ReadError::Malformed("resource item outside data"))?;
        let item_len = usize::try_from(
            be_u32(bytes, item_pos).ok_or(ReadError::Malformed("missing item length"))?,
        )
        .map_err(|_| ReadError::Malformed("item length overflow"))?;
        let payload_start = item_pos + 4;
        let payload_end = payload_start
            .checked_add(item_len)
            .filter(|&end| end <= data_end)
            .ok_or(ReadError::Malformed("resource payload truncated"))?;
        total_extracted = total_extracted
            .checked_add(item_len)
            .filter(|&sum| sum <= MAX_RSRC_BYTES)
            .ok_or(ReadError::LimitExceeded {
                resource: "resource payload bytes",
                limit: MAX_RSRC_BYTES,
            })?;
        out.entries
            .entry(os_type)
            .or_insert_with(|| bytes[payload_start..payload_end].to_vec());
    }
    Ok(out)
}
