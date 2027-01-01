use super::bytes::Reader;
use super::error::FontError;
use super::limits::{check_table_count, FontLimits};
use super::notes::FontNote;
use super::sfnt::{check_flavor, read_sfnt_at, Font};
use crate::read::dimensions::group_digits;
use crate::read::guard::human_bytes;

pub const MAX_MEMBERS: usize = 256;
pub const MAX_OUTPUT_BYTES: u64 = 4 << 30;

const TAG: [u8; 4] = *b"ttcf";
const DSIG: [u8; 4] = *b"DSIG";
const DIRECTORY_HEADER: usize = 12;
const DIRECTORY_ENTRY: usize = 16;
const ENTRY_LENGTH_AT: usize = 12;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Collection {
    members: Vec<usize>,
    reserved: Vec<(usize, usize)>,
    signature: bool,
}

impl Collection {
    pub fn len(&self) -> usize {
        self.members.len()
    }

    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }
}

fn outside(member: usize) -> FontError {
    FontError::damaged(format!(
        "the directory of member {member} lies outside the file"
    ))
}

pub fn read_collection(data: &[u8], _limits: &FontLimits) -> Result<Collection, FontError> {
    let mut reader = Reader::new(data);
    if reader.tag()? != TAG {
        return Err(FontError::damaged("it is not a font collection"));
    }
    let (major, minor) = (reader.u16()?, reader.u16()?);
    if !matches!((major, minor), (1, 0) | (2, 0)) {
        return Err(FontError::damaged(format!(
            "it has the unknown collection version {major}.{minor}"
        )));
    }
    let count = reader.u32()? as usize;
    if count == 0 {
        return Err(FontError::damaged("it holds no fonts"));
    }
    if count > MAX_MEMBERS {
        return Err(FontError::refused(
            "font-collection-members",
            format!(
                "The collection declares {} fonts, above the {} Iqleb unpacks.",
                group_digits(count as u64),
                group_digits(MAX_MEMBERS as u64)
            ),
        ));
    }
    let mut members = Vec::with_capacity(count.min(MAX_MEMBERS));
    for _ in 0..count {
        members.push(reader.u32()? as usize);
    }
    let mut signature = false;
    if major == 2 {
        let tag = reader.tag()?;
        let length = reader.u32()?;
        reader.u32()?;
        signature = tag == DSIG && length > 0;
    }
    let mut reserved = Vec::with_capacity((count + 1).min(MAX_MEMBERS + 1));
    reserved.push((0, reader.position(), 0));
    for (index, offset) in members.iter().enumerate() {
        let table_count = offset
            .checked_add(DIRECTORY_HEADER)
            .and_then(|end| data.get(*offset..end))
            .map(|head| usize::from(u16::from_be_bytes([head[4], head[5]])))
            .ok_or_else(|| outside(index))?;
        if table_count > super::limits::MAX_TABLES {
            check_table_count(table_count)?;
        }
        let end = offset + DIRECTORY_HEADER + DIRECTORY_ENTRY * table_count;
        if end > data.len() {
            return Err(outside(index));
        }
        reserved.push((*offset, end, index + 1));
    }
    reserved.sort_unstable();
    if let Some(pair) = reserved.windows(2).find(|pair| pair[0].1 > pair[1].0) {
        let name = |who: usize| match who {
            0 => "the collection header".to_owned(),
            member => format!("the directory of member {}", member - 1),
        };
        return Err(FontError::damaged(format!(
            "{} and {} overlap",
            name(pair[0].2),
            name(pair[1].2)
        )));
    }
    let mut declared: u64 = 0;
    for (index, offset) in members.iter().enumerate() {
        let mut head = Reader::new(&data[*offset..]);
        check_flavor(head.u32()?)?;
        let table_count = usize::from(head.u16()?);
        check_table_count(table_count)?;
        for entry in 0..table_count {
            let at = offset + DIRECTORY_HEADER + DIRECTORY_ENTRY * entry + ENTRY_LENGTH_AT;
            let length = &data[at..at + 4];
            declared += u64::from(u32::from_be_bytes([
                length[0], length[1], length[2], length[3],
            ]));
        }
        if declared > MAX_OUTPUT_BYTES {
            return Err(FontError::refused(
                "font-collection-bytes",
                format!(
                    "The collection's fonts declare more than the {} of output Iqleb writes for one collection, counting the tables shared between fonts once for each (reached at font {}).",
                    human_bytes(MAX_OUTPUT_BYTES),
                    index
                ),
            ));
        }
    }
    Ok(Collection {
        members,
        reserved: reserved
            .into_iter()
            .map(|(start, end, _)| (start, end))
            .collect(),
        signature,
    })
}

pub fn read_member(
    data: &[u8],
    collection: &Collection,
    index: usize,
    limits: &FontLimits,
) -> Result<Font, FontError> {
    let start = *collection
        .members
        .get(index)
        .ok_or_else(|| FontError::damaged(format!("it has no member {index}")))?;
    let mut font = read_sfnt_at(data, start, &collection.reserved, limits)?;
    if collection.signature {
        font.wrapper.lost.push(FontNote::CollectionSignatureDropped);
    }
    Ok(font)
}
