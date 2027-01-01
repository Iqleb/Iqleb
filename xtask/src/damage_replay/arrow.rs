use super::ranges::{push, uint, ValueRange};

const BUFFERS: &str =
    "stored column buffer (validity, offsets or data) in a batch body with no checksum";
const NAMES: &str = "column name text in the schema with no checksum";
const CONTINUATION: u64 = 0xFFFF_FFFF;
const SCHEMA: u64 = 1;
const DICTIONARY_BATCH: u64 = 2;

#[derive(Clone, Copy)]
struct Table<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Table<'a> {
    fn root(bytes: &'a [u8], base: usize) -> Option<Self> {
        Some(Self {
            bytes,
            at: base.checked_add(uint(bytes, base, 4, false)? as usize)?,
        })
    }

    fn slot(&self, index: usize) -> Option<usize> {
        let back = uint(self.bytes, self.at, 4, false)? as u32 as i32;
        let vtable = self.at.checked_add_signed(-(back as isize))?;
        if 6 + 2 * index > uint(self.bytes, vtable, 2, false)? as usize {
            return None;
        }
        match uint(self.bytes, vtable + 4 + 2 * index, 2, false)? {
            0 => None,
            offset => Some(self.at + offset as usize),
        }
    }

    fn number(&self, index: usize, width: usize) -> Option<u64> {
        uint(self.bytes, self.slot(index)?, width, false)
    }

    fn target(&self, index: usize) -> Option<usize> {
        let slot = self.slot(index)?;
        slot.checked_add(uint(self.bytes, slot, 4, false)? as usize)
    }

    fn table(&self, index: usize) -> Option<Table<'a>> {
        Some(Table {
            bytes: self.bytes,
            at: self.target(index)?,
        })
    }

    fn vector(&self, index: usize) -> Option<(usize, usize)> {
        let target = self.target(index)?;
        let length = uint(self.bytes, target, 4, false)? as usize;
        (length <= self.bytes.len()).then_some((target + 4, length))
    }

    fn tables(&self, index: usize) -> Option<Vec<Table<'a>>> {
        let (start, length) = self.vector(index)?;
        (0..length)
            .map(|item| {
                let at = start + 4 * item;
                Some(Table {
                    bytes: self.bytes,
                    at: at.checked_add(uint(self.bytes, at, 4, false)? as usize)?,
                })
            })
            .collect()
    }
}

fn names(fields: Vec<Table<'_>>, total: usize, found: &mut Vec<ValueRange>) {
    for field in fields {
        if let Some((start, length)) = field.vector(0) {
            push(found, start, length, total, NAMES);
        }
        names(field.tables(5).unwrap_or_default(), total, found);
    }
}

pub(super) fn arrow(bytes: &[u8], found: &mut Vec<ValueRange>) -> Option<()> {
    let total = bytes.len();
    let mut at = 8;
    while at < total {
        let length_at = if uint(bytes, at, 4, false)? == CONTINUATION {
            at + 4
        } else {
            at
        };
        let metadata = uint(bytes, length_at, 4, false)? as usize;
        if metadata == 0 {
            break;
        }
        let start = length_at + 4;
        let message = Table::root(bytes, start)?;
        let body = start + metadata;
        let kind = message.number(1, 1)?;
        let header = message.table(2)?;
        if kind == SCHEMA {
            names(header.tables(1)?, total, found);
        } else {
            let batch = if kind == DICTIONARY_BATCH {
                header.table(1)?
            } else {
                header
            };
            let (buffers, count) = batch.vector(2)?;
            for index in 0..count {
                let buffer = buffers + 16 * index;
                let offset = uint(bytes, buffer, 8, false)? as usize;
                let length = uint(bytes, buffer + 8, 8, false)? as usize;
                push(found, body.checked_add(offset)?, length, total, BUFFERS);
            }
        }
        at = body.checked_add(message.number(3, 8).unwrap_or(0) as usize)?;
    }
    let footer = total.checked_sub(10 + uint(bytes, total.checked_sub(10)?, 4, false)? as usize)?;
    names(
        Table::root(bytes, footer)?.table(1)?.tables(1)?,
        total,
        found,
    );
    Some(())
}
