use std::collections::HashMap;

use super::input::{uint_of, Input};
use super::layout::Layout;
use super::text::is_text;
use crate::read::guard::{Budget, Charge, Charged, CopiedText};
use crate::IqlebError;

const MAX_ENTRIES: u64 = 1_000_000;
const ENTRY_BYTES: u64 = 64;
const BINARY: u8 = 129;
const MAX_STRL_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Clone, Copy)]
pub(super) struct Pointer {
    version_bytes: usize,
}

impl Pointer {
    pub(super) fn new(layout: &Layout) -> Self {
        Self {
            version_bytes: (layout.strl_version_bits / 8) as usize,
        }
    }

    pub(super) fn split(self, cell: &[u8], big_endian: bool) -> (u64, u64) {
        let (version, offset) = cell.split_at(self.version_bytes);
        (uint_of(version, big_endian), uint_of(offset, big_endian))
    }
}

#[derive(Clone, Copy)]
struct Entry {
    at: u64,
    len: u32,
    binary: bool,
}

pub(super) struct Strl {
    pub(super) bytes: Charged<Vec<u8>>,
    pub(super) binary: bool,
}

pub(super) struct StrlIndex {
    entries: HashMap<(u64, u64), Entry>,
    pub(super) holds_binary: bool,
    copied: CopiedText,
    _charge: Charge,
}

impl StrlIndex {
    pub(super) fn build(
        input: &mut Input,
        layout: &Layout,
        budget: &Budget,
    ) -> Result<Option<Self>, IqlebError> {
        let Some((start, end)) = layout.strls else {
            return Ok(None);
        };
        let charge = budget.reserve("Stata strL index", MAX_ENTRIES * ENTRY_BYTES)?;
        let header = 3 + 4 + layout.strl_offset_width as u64 + 1 + 4;
        let mut entries = HashMap::new();
        let mut holds_binary = false;
        let mut at = start;
        while at + 3 <= end && input.read(at, 3)?[..] == *b"GSO" {
            if entries.len() as u64 >= MAX_ENTRIES {
                return Err(input.damaged("long-string section"));
            }
            let bytes = input.read(at, header)?;
            let version = uint_of(&bytes[3..7], layout.big_endian);
            let offset_end = 7 + layout.strl_offset_width;
            let offset = uint_of(&bytes[7..offset_end], layout.big_endian);
            let len = uint_of(&bytes[offset_end + 1..offset_end + 5], layout.big_endian);
            let data = at + header;
            if len > MAX_STRL_BYTES || data + len > end {
                return Err(input.damaged("long-string section"));
            }
            let binary =
                bytes[offset_end] == BINARY && !is_text(&input.read(data, len)?, layout.utf8);
            holds_binary |= binary;
            entries.insert(
                (version, offset),
                Entry {
                    at: data,
                    len: len as u32,
                    binary,
                },
            );
            at = data + len;
        }
        Ok(Some(Self {
            entries,
            holds_binary,
            copied: CopiedText::new(input.path(), "repeated long strings", input.len),
            _charge: charge,
        }))
    }

    pub(super) fn fetch(
        &mut self,
        input: &mut Input,
        version: u64,
        offset: u64,
    ) -> Result<Option<Strl>, IqlebError> {
        if version == 0 && offset == 0 {
            return Ok(None);
        }
        match self.entries.get(&(version, offset)) {
            Some(&Entry { at, len, binary }) => {
                self.copied.add(u64::from(len))?;
                let bytes = input.read(at, u64::from(len))?;
                Ok(Some(Strl { bytes, binary }))
            }
            None => Err(input.damaged("long-string pointer")),
        }
    }
}
