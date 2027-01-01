use std::path::Path;

use super::super::error::{CodecError, StructureLimit};
use super::super::limits::StructureGuard;

pub(super) use crate::iso_bmff::FourCc;
use crate::iso_bmff::{read_header, Fault, Siblings};
use crate::read::guard::{charged_vec, Budget, Charged};

#[cfg(test)]
thread_local! {
    pub(super) static STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

pub(super) fn step() {
    #[cfg(test)]
    STEPS.with(|steps| steps.set(steps.get() + 1));
}

pub(super) fn damaged(what: &str) -> CodecError {
    CodecError::Damaged(format!("the MP4 or MOV structure is damaged: {what}"))
}

pub(super) fn no_room<T>(count: usize, held: usize) -> CodecError {
    CodecError::Limit(StructureLimit::Memory {
        bytes: held.saturating_add(count.saturating_mul(size_of::<T>())),
        budget: held,
    })
}

pub(super) fn reserved<T>(count: usize, held: usize) -> Result<Vec<T>, CodecError> {
    charged_vec(&Budget::new(Path::new(""), u64::MAX), "", count as u64)
        .map(Charged::keep_charged_for_the_whole_conversion)
        .map_err(|_| no_room::<T>(count, held))
}

pub(super) fn take_room(room: &mut usize, bytes: usize) -> Result<(), CodecError> {
    let Some(left) = room.checked_sub(bytes) else {
        return Err(CodecError::Limit(StructureLimit::Memory {
            bytes,
            budget: *room,
        }));
    };
    *room = left;
    Ok(())
}

pub(super) fn listed<T>(
    items: impl Iterator<Item = T>,
    room: &mut usize,
) -> Result<Vec<T>, CodecError> {
    let count = items.size_hint().0;
    take_room(room, count.saturating_mul(size_of::<T>()))?;
    let mut list = reserved(count, *room)?;
    list.extend(items);
    Ok(list)
}

#[derive(Clone, Copy)]
pub(super) struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    pub(super) fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    pub(super) fn remaining(&self) -> usize {
        self.data.len() - self.pos
    }

    pub(super) fn rest(&self) -> &'a [u8] {
        &self.data[self.pos..]
    }

    pub(super) fn bytes(&mut self, len: usize) -> Result<&'a [u8], CodecError> {
        if len > self.remaining() {
            return Err(damaged("a box ends early"));
        }
        let out = &self.data[self.pos..self.pos + len];
        self.pos += len;
        Ok(out)
    }

    pub(super) fn skip(&mut self, len: usize) -> Result<(), CodecError> {
        self.bytes(len).map(|_| ())
    }

    pub(super) fn array<const N: usize>(&mut self) -> Result<[u8; N], CodecError> {
        let mut out = [0; N];
        out.copy_from_slice(self.bytes(N)?);
        Ok(out)
    }

    pub(super) fn u8(&mut self) -> Result<u8, CodecError> {
        Ok(self.array::<1>()?[0])
    }

    pub(super) fn u16(&mut self) -> Result<u16, CodecError> {
        Ok(u16::from_be_bytes(self.array()?))
    }

    pub(super) fn u24(&mut self) -> Result<u32, CodecError> {
        let [a, b, c] = self.array()?;
        Ok(u32::from_be_bytes([0, a, b, c]))
    }

    pub(super) fn u32(&mut self) -> Result<u32, CodecError> {
        Ok(u32::from_be_bytes(self.array()?))
    }

    pub(super) fn i32(&mut self) -> Result<i32, CodecError> {
        Ok(i32::from_be_bytes(self.array()?))
    }

    pub(super) fn u64(&mut self) -> Result<u64, CodecError> {
        Ok(u64::from_be_bytes(self.array()?))
    }

    pub(super) fn full_box(&mut self) -> Result<(u8, u32), CodecError> {
        Ok((self.u8()?, self.u24()?))
    }

    pub(super) fn sized(&mut self, version: u8) -> Result<u64, CodecError> {
        if version == 1 {
            self.u64()
        } else {
            self.u32().map(u64::from)
        }
    }

    pub(super) fn entries<T>(
        &mut self,
        entry_bytes: usize,
        mut read: impl FnMut(&mut Self) -> Result<T, CodecError>,
    ) -> Result<Vec<T>, CodecError> {
        let count = self.count(entry_bytes)?;
        let mut out = reserved(count, self.data.len())?;
        for _ in 0..count {
            out.push(read(self)?);
        }
        Ok(out)
    }

    pub(super) fn count(&mut self, entry_bytes: usize) -> Result<usize, CodecError> {
        let count = self.u32()? as usize;
        if count.saturating_mul(entry_bytes) > self.remaining() {
            return Err(damaged("a table declares more entries than it holds"));
        }
        Ok(count)
    }
}

fn fault(fault: Fault) -> CodecError {
    match fault {
        Fault::Short => damaged("a box ends early"),
        Fault::TooShort(_) => damaged("a box is shorter than its header"),
        Fault::Overrun(_) => damaged("a box runs past its parent"),
    }
}

pub(super) fn header(cursor: &mut Cursor<'_>) -> Result<(FourCc, usize), CodecError> {
    let found = read_header(cursor.rest()).map_err(fault)?;
    cursor.skip(found.header_len)?;
    Ok((found.kind, found.total - found.header_len))
}

pub(super) fn children<'a>(
    data: &'a [u8],
    guard: &mut StructureGuard,
    mut visit: impl FnMut(FourCc, &'a [u8], &mut StructureGuard) -> Result<(), CodecError>,
) -> Result<(), CodecError> {
    guard.enter()?;
    let mut siblings = Siblings::new(data);
    while siblings.remaining() >= 8 {
        guard.element()?;
        let (kind, body) = siblings.next_box().map_err(fault)?;
        visit(kind, body, guard)?;
    }
    guard.leave();
    Ok(())
}

pub(super) fn find<'a>(
    data: &'a [u8],
    want: &FourCc,
    guard: &mut StructureGuard,
) -> Result<Option<&'a [u8]>, CodecError> {
    let mut found = None;
    children(data, guard, |kind, body, _| {
        if &kind == want && found.is_none() {
            found = Some(body);
        }
        Ok(())
    })?;
    Ok(found)
}

pub(super) fn put(out: &mut Vec<u8>, kind: &FourCc, body: impl FnOnce(&mut Vec<u8>)) {
    let start = out.len();
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(kind);
    body(out);
    let size = u32::try_from(out.len() - start).unwrap_or(u32::MAX);
    out[start..start + 4].copy_from_slice(&size.to_be_bytes());
}

pub(super) fn put_full(
    out: &mut Vec<u8>,
    kind: &FourCc,
    version: u8,
    flags: u32,
    body: impl FnOnce(&mut Vec<u8>),
) {
    put(out, kind, |out| {
        out.push(version);
        out.extend_from_slice(&flags.to_be_bytes()[1..]);
        body(out);
    });
}

pub(super) fn descriptor_len(cursor: &mut Cursor<'_>) -> Result<usize, CodecError> {
    let mut len = 0_usize;
    for _ in 0..4 {
        let byte = cursor.u8()?;
        len = (len << 7) | usize::from(byte & 0x7F);
        if byte & 0x80 == 0 {
            return Ok(len);
        }
    }
    Ok(len)
}

pub(super) fn put_descriptor(out: &mut Vec<u8>, tag: u8, body: &[u8]) {
    out.push(tag);
    let len = body.len() as u32;
    out.extend_from_slice(&[
        0x80 | ((len >> 21) & 0x7F) as u8,
        0x80 | ((len >> 14) & 0x7F) as u8,
        0x80 | ((len >> 7) & 0x7F) as u8,
        (len & 0x7F) as u8,
    ]);
    out.extend_from_slice(body);
}
