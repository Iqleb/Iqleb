use parquet::basic::PageType;

use super::protocol::{
    skip_value, struct_fields, SliceProtocol, TType, WireResult, INVALID, MAX_SKIP_DEPTH,
};

#[derive(Debug)]
pub(super) struct PageHeaderLite {
    pub(super) type_: i32,
    pub(super) uncompressed_page_size: i32,
    pub(super) compressed_page_size: i32,
    pub(super) num_values: Option<i32>,
    pub(super) v2_levels_byte_length: Option<i64>,
    pub(super) level_encodings: [Option<i32>; 2],
    pub(super) encoding: Option<i32>,
    pub(super) v2_level_lengths: Option<[i32; 2]>,
    pub(super) uncompressed_flag_at: Option<usize>,
    pub(super) crc: Option<i32>,
}

pub(super) fn read_page_header(protocol: &mut SliceProtocol<'_>) -> WireResult<PageHeaderLite> {
    let total = protocol.buf.len();
    let mut type_ = None;
    let mut uncompressed_page_size = None;
    let mut compressed_page_size = None;
    let mut crc = None;
    let mut data_page = None;
    let mut dictionary_page_num_values = None;
    let mut data_page_v2 = None;
    struct_fields(protocol, |protocol, wire, id| {
        match id {
            1 => type_ = Some(read_required_i32(protocol, wire)?),
            2 => uncompressed_page_size = Some(read_required_i32(protocol, wire)?),
            3 => compressed_page_size = Some(read_required_i32(protocol, wire)?),
            4 if wire == TType::I32 => crc = Some(protocol.read_i32()?),
            5 => data_page = Some(read_data_page_header(protocol, wire)?),
            7 => dictionary_page_num_values = Some(read_dictionary_num_values(protocol, wire)?),
            8 => data_page_v2 = Some(read_data_page_header_v2(protocol, wire)?),
            _ => return Ok(None),
        }
        Ok(Some(()))
    })?;
    let type_ = type_.ok_or(INVALID)?;
    let num_values = if type_ == PageType::DATA_PAGE as i32 {
        data_page.as_ref().map(|page| page.num_values)
    } else if type_ == PageType::DICTIONARY_PAGE as i32 {
        dictionary_page_num_values
    } else if type_ == PageType::DATA_PAGE_V2 as i32 {
        data_page_v2.as_ref().map(|v2| v2.num_values)
    } else {
        None
    };
    Ok(PageHeaderLite {
        type_,
        uncompressed_page_size: uncompressed_page_size.ok_or(INVALID)?,
        compressed_page_size: compressed_page_size.ok_or(INVALID)?,
        num_values,
        v2_levels_byte_length: data_page_v2.as_ref().map(|v2| v2.levels_byte_length),
        encoding: data_page.as_ref().map_or_else(
            || data_page_v2.as_ref().and_then(|v2| v2.encoding),
            |page| page.encoding,
        ),
        v2_level_lengths: data_page_v2.as_ref().map(|v2| v2.level_lengths),
        level_encodings: data_page.map_or([None; 2], |page| [page.definition, page.repetition]),
        uncompressed_flag_at: data_page_v2
            .and_then(|v2| v2.uncompressed_flag_remaining)
            .map(|remaining| total - remaining),
        crc,
    })
}

fn read_required_i32(protocol: &mut SliceProtocol<'_>, field_type: TType) -> WireResult<i32> {
    if field_type != TType::I32 {
        return Err(INVALID);
    }
    protocol.read_i32()
}

fn require_struct(field_type: TType) -> WireResult<()> {
    if field_type != TType::Struct {
        return Err(INVALID);
    }
    Ok(())
}

struct DataPageHeaderInfo {
    num_values: i32,
    definition: Option<i32>,
    repetition: Option<i32>,
    encoding: Option<i32>,
}

struct DataPageHeaderV2Info {
    num_values: i32,
    levels_byte_length: i64,
    level_lengths: [i32; 2],
    encoding: Option<i32>,
    uncompressed_flag_remaining: Option<usize>,
}

fn read_data_page_header_v2(
    protocol: &mut SliceProtocol<'_>,
    field_type: TType,
) -> WireResult<DataPageHeaderV2Info> {
    require_struct(field_type)?;
    protocol.read_struct_begin();
    let mut num_values = None;
    let mut def_levels = None;
    let mut rep_levels = None;
    let mut encoding = None;
    let mut uncompressed_flag_remaining = None;
    loop {
        let remaining = protocol.buf.len();
        let (child_type, child_id) = protocol.read_field_begin()?;
        if child_type == TType::Stop {
            break;
        }
        if child_id == 7 && protocol.pending_read_bool_value == Some(false) {
            uncompressed_flag_remaining = Some(remaining);
        }
        match child_id {
            1 => num_values = Some(read_required_i32(protocol, child_type)?),
            4 => encoding = Some(read_required_i32(protocol, child_type)?),
            5 => def_levels = Some(read_required_i32(protocol, child_type)?),
            6 => rep_levels = Some(read_required_i32(protocol, child_type)?),
            _ => skip_value(protocol, child_type, MAX_SKIP_DEPTH)?,
        }
    }
    protocol.read_struct_end();
    let def_levels = def_levels.ok_or(INVALID)?;
    let rep_levels = rep_levels.ok_or(INVALID)?;
    Ok(DataPageHeaderV2Info {
        num_values: num_values.ok_or(INVALID)?,
        levels_byte_length: i64::from(def_levels) + i64::from(rep_levels),
        level_lengths: [def_levels, rep_levels],
        encoding,
        uncompressed_flag_remaining,
    })
}

fn read_dictionary_num_values(
    protocol: &mut SliceProtocol<'_>,
    field_type: TType,
) -> WireResult<i32> {
    require_struct(field_type)?;
    struct_fields(protocol, |protocol, wire, id| {
        if id != 1 {
            return Ok(None);
        }
        read_required_i32(protocol, wire).map(Some)
    })?
    .ok_or(INVALID)
}

fn read_data_page_header(
    protocol: &mut SliceProtocol<'_>,
    field_type: TType,
) -> WireResult<DataPageHeaderInfo> {
    require_struct(field_type)?;
    let (mut num_values, mut definition, mut repetition, mut encoding) = (None, None, None, None);
    struct_fields(protocol, |protocol, wire, id| {
        let field = match id {
            1 => &mut num_values,
            2 => &mut encoding,
            3 => &mut definition,
            4 => &mut repetition,
            _ => return Ok(None),
        };
        *field = Some(read_required_i32(protocol, wire)?);
        Ok(Some(()))
    })?;
    Ok(DataPageHeaderInfo {
        num_values: num_values.ok_or(INVALID)?,
        definition,
        repetition,
        encoding,
    })
}
