use std::sync::Arc;

use super::input::{invalid, Input};
use crate::convert::admission::too_large;
use crate::read::dbf;
use crate::read::sqlite::shared_members;
use crate::{InputEncoding, IqlebError};

pub(super) const RECORD: u64 = 80;
pub(super) const MAX_VARIABLES: u64 = 9_999;
pub(super) const MAX_ROW_BYTES: u64 = 16 * 1024 * 1024;
const VARIABLE_CAPACITY: usize = 9_999;
const MAX_MEMBERS: usize = 10_000;
const NAMESTR: u64 = 140;
const FIRST_SCAN: u64 = RECORD * 8;
const SCAN_CHUNK: u64 = RECORD * 13_107;
const MEMBER_HEADER: &[u8] =
    b"HEADER RECORD*******MEMBER  HEADER RECORD!!!!!!!0000000000000000016000000";
const DESCRIPTOR_HEADER: &[u8] =
    b"HEADER RECORD*******DSCRPTR HEADER RECORD!!!!!!!000000000000000000000000000000  ";
const NAMESTR_HEADER: &[u8] = b"HEADER RECORD*******NAMESTR HEADER RECORD!!!!!!!000000";
const OBS_HEADER: &[u8] =
    b"HEADER RECORD*******OBS     HEADER RECORD!!!!!!!000000000000000000000000000000  ";
const LIBRARY_HEADER: &[u8] =
    b"HEADER RECORD*******LIBRARY HEADER RECORD!!!!!!!000000000000000000000000000000  ";

#[cfg(test)]
thread_local! {
    static STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

pub(super) struct Variable {
    pub(super) name: String,
    pub(super) numeric: bool,
    pub(super) width: usize,
    pub(super) format: String,
    pub(super) label: String,
    pub(super) offset: usize,
}

pub(crate) struct Member {
    pub(super) name: String,
    count: u64,
    namestr_at: u64,
    data_start: u64,
    end: u64,
}

pub(super) struct Layout {
    pub(super) name: String,
    pub(super) variables: Vec<Variable>,
    pub(super) row_len: usize,
    pub(super) rows: u64,
    pub(super) data_start: u64,
}

pub(super) fn trimmed(bytes: &[u8]) -> &[u8] {
    let end = bytes
        .iter()
        .rposition(|b| *b != b' ')
        .map_or(0, |at| at + 1);
    &bytes[..end]
}

pub(super) fn decode_text(encoding: Option<InputEncoding>, bytes: &[u8]) -> Result<String, String> {
    let bytes = trimmed(bytes);
    match encoding {
        None => std::str::from_utf8(bytes)
            .ok()
            .filter(|text| text.is_ascii())
            .map(str::to_owned)
            .ok_or_else(|| {
                "is not ASCII text — XPORT files record no encoding, so name it with --input-encoding (for example windows-1252)".to_owned()
            }),
        Some(encoding) => dbf::pages::decode(encoding, bytes).map_err(|byte| {
            format!("holds byte 0x{byte:02X}, which {encoding} does not define")
        }),
    }
}

fn text(
    input: &Input,
    encoding: Option<InputEncoding>,
    bytes: &[u8],
    what: &str,
) -> Result<String, IqlebError> {
    decode_text(encoding, bytes)
        .map_err(|reason| invalid(input.path(), format!("a {what} {reason}")))
}

fn check_library(input: &mut Input) -> Result<(), IqlebError> {
    let head = input.read(0, input.len.min(RECORD * 3))?;
    if head.starts_with(LIBRARY_HEADER) {
        if head.len() < (RECORD * 3) as usize {
            return Err(input.truncated());
        }
        return if &head[80..104] == b"SAS     SAS     SASLIB  " {
            Ok(())
        } else {
            Err(input.damaged("library header"))
        };
    }
    let reason = if head.starts_with(b"HEADER RECORD*******LIBV8   ") {
        "SAS transport version 8 (LIBV8) is not supported — Iqleb reads version 5 (LIBRARY)"
    } else if head.windows(14).any(|window| window == b"**COMPRESSED**") {
        "a PROC CPORT file is not a transport library — Iqleb reads version 5 XPORT files"
    } else {
        "it does not start like a SAS transport file"
    };
    Err(invalid(input.path(), reason))
}

fn digits(bytes: &[u8]) -> Option<u64> {
    bytes.iter().all(u8::is_ascii_digit).then(|| {
        bytes
            .iter()
            .fold(0, |acc, b| acc * 10 + u64::from(b - b'0'))
    })
}

fn member_entry(input: &mut Input, at: u64) -> Result<Member, IqlebError> {
    let head = input.read(at, RECORD * 5)?;
    let record = |index: usize| &head[index * 80..(index + 1) * 80];
    let damaged = || input.damaged("member header");
    let header = record(0);
    if !header.starts_with(MEMBER_HEADER) || &header[78..] != b"  " {
        return Err(damaged());
    }
    match digits(&header[73..78]) {
        Some(NAMESTR) => {}
        Some(size) => {
            return Err(invalid(
                input.path(),
                format!("a member declares {size}-byte NAMESTR records — Iqleb reads the 140-byte records, not the 136-byte VAX/VMS ones"),
            ))
        }
        None => return Err(damaged()),
    }
    if record(1) != DESCRIPTOR_HEADER
        || &record(2)[..8] != b"SAS     "
        || &record(2)[16..24] != b"SASDATA "
    {
        return Err(damaged());
    }
    let name = text(input, None, &record(2)[8..16], "member name")?;
    let namestr = record(4);
    if !namestr.starts_with(NAMESTR_HEADER) || namestr[58..] != *b"00000000000000000000  " {
        return Err(damaged());
    }
    let count = digits(&namestr[54..58]).ok_or_else(damaged)?;
    let namestr_at = at + RECORD * 5;
    let data_start = namestr_at + (count * NAMESTR).div_ceil(RECORD) * RECORD + RECORD;
    if data_start > input.len {
        return Err(input.truncated());
    }
    let obs = input.read(data_start - RECORD, RECORD)?;
    if obs[..] != *OBS_HEADER {
        return Err(input.damaged("observation header"));
    }
    Ok(Member {
        name,
        count,
        namestr_at,
        data_start,
        end: input.len,
    })
}

fn next_member(input: &mut Input, from: u64) -> Result<u64, IqlebError> {
    let mut at = from;
    let mut scan = FIRST_SCAN;
    while at < input.len {
        let len = scan.min(input.len - at);
        #[cfg(test)]
        STEPS.with(|steps| steps.set(steps.get() + len));
        let chunk = input.read(at, len)?;
        if let Some(found) = chunk
            .as_chunks::<{ RECORD as usize }>()
            .0
            .iter()
            .position(|record| record.starts_with(MEMBER_HEADER))
        {
            return Ok(at + found as u64 * RECORD);
        }
        at += len;
        scan = (scan * 2).min(SCAN_CHUNK);
    }
    Ok(input.len)
}

pub(super) fn members(input: &mut Input) -> Result<Arc<Vec<Member>>, IqlebError> {
    let path = input.path().to_path_buf();
    shared_members(&path, || list_members(input))
}

fn list_members(input: &mut Input) -> Result<Vec<Member>, IqlebError> {
    check_library(input)?;
    let mut members: Vec<Member> = Vec::new();
    let mut at = RECORD * 3;
    while at < input.len {
        if members.len() >= MAX_MEMBERS {
            return Err(invalid(
                input.path(),
                format!("it holds more than {MAX_MEMBERS} members"),
            ));
        }
        let mut member = member_entry(input, at)?;
        at = next_member(input, member.data_start)?;
        member.end = at;
        members.push(member);
    }
    Ok(members)
}

pub(super) fn read_layout(
    input: &mut Input,
    member: &Member,
    encoding: Option<InputEncoding>,
) -> Result<Layout, IqlebError> {
    if member.count == 0 {
        return Err(IqlebError::EmptyInput {
            path: input.path().display().to_string(),
            detail: crate::Detail::None,
        });
    }
    if member.count > MAX_VARIABLES {
        return Err(input.damaged("variable count"));
    }
    let bytes = input.read(member.namestr_at, member.count * NAMESTR)?;
    let mut variables = Vec::with_capacity((member.count as usize).min(VARIABLE_CAPACITY));
    let mut offset = 0usize;
    for entry in bytes.as_chunks::<{ NAMESTR as usize }>().0 {
        let number = |at: usize| usize::from(u16::from_be_bytes([entry[at], entry[at + 1]]));
        let (numeric, width) = match number(0) {
            1 if (2..=8).contains(&number(4)) => (true, number(4)),
            2 if number(4) >= 1 => (false, number(4)),
            _ => return Err(input.damaged("variable description")),
        };
        let format_name = text(input, encoding, &entry[56..64], "format name")?;
        let (format_width, decimals) = (number(64), number(66));
        let format = match (format_name.is_empty(), format_width, decimals) {
            (true, 0, _) => String::new(),
            _ => format!(
                "{format_name}{}.{}",
                if format_width > 0 {
                    format_width.to_string()
                } else {
                    String::new()
                },
                if decimals > 0 {
                    decimals.to_string()
                } else {
                    String::new()
                }
            ),
        };
        variables.push(Variable {
            name: text(input, encoding, &entry[8..16], "column name")?,
            numeric,
            width,
            format,
            label: text(input, encoding, &entry[16..56], "variable label")?,
            offset,
        });
        offset += width;
        if offset as u64 > MAX_ROW_BYTES {
            return Err(too_large(
                input.path(),
                "a SAS transport observation",
                offset,
                MAX_ROW_BYTES as usize,
            ));
        }
    }
    let total = member.end - member.data_start;
    let tail_len = total.min(RECORD - 1);
    let tail = input.read(member.end - tail_len, tail_len)?;
    let blanks = tail.iter().rev().take_while(|b| **b == b' ').count() as u64;
    let rows = (total - blanks).div_ceil(offset as u64);
    if !total.is_multiple_of(RECORD) {
        return Err(input.truncated());
    }
    if rows * offset as u64 > total {
        return Err(input.damaged("observation data"));
    }
    Ok(Layout {
        name: member.name.clone(),
        variables,
        row_len: offset,
        rows,
        data_start: member.data_start,
    })
}

#[cfg(test)]
mod tests;
