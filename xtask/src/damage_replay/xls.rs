use super::ranges::{push, uint, ValueRange};

const NUMBER: &str = "stored cell number with no checksum";
const TEXT: &str = "stored cell text, sheet name or shared string text with no checksum";
const INDEX: &str = "stored shared-string index of a text cell with no checksum";
const FREE_SECTOR: u64 = 0xFFFF_FFFA;

fn sector_chain(fat: &[u32], start: u64) -> Vec<usize> {
    let mut sectors = Vec::new();
    let mut at = start;
    while at < FREE_SECTOR && sectors.len() <= fat.len() {
        sectors.push(at as usize);
        let Some(next) = fat.get(at as usize) else {
            break;
        };
        at = u64::from(*next);
    }
    sectors
}

fn stream_offsets(bytes: &[u8]) -> Option<Vec<usize>> {
    let sector = 1usize << uint(bytes, 30, 2, false)?;
    let location = |index: usize| (index + 1) * sector;
    let words = |index: usize| {
        (0..sector / 4).map_while(move |word| uint(bytes, location(index) + 4 * word, 4, false))
    };
    let mut fat_sectors: Vec<usize> = (0..109)
        .filter_map(|slot| uint(bytes, 76 + 4 * slot, 4, false))
        .filter(|id| *id < FREE_SECTOR)
        .map(|id| id as usize)
        .collect();
    let mut difat = uint(bytes, 68, 4, false)?;
    while difat < FREE_SECTOR && fat_sectors.len() < bytes.len() {
        let entries: Vec<u64> = words(difat as usize).collect();
        let (next, ids) = entries.split_last()?;
        fat_sectors.extend(
            ids.iter()
                .filter(|id| **id < FREE_SECTOR)
                .map(|id| *id as usize),
        );
        difat = *next;
    }
    let fat: Vec<u32> = fat_sectors
        .iter()
        .flat_map(|index| words(*index).map(|word| word as u32))
        .collect();
    let directory: Vec<u8> = sector_chain(&fat, uint(bytes, 48, 4, false)?)
        .into_iter()
        .flat_map(|index| {
            bytes
                .get(location(index)..location(index + 1))
                .unwrap_or(&[])
        })
        .copied()
        .collect();
    let entry = directory.as_chunks::<128>().0.iter().find(|entry| {
        let length = uint(*entry, 64, 2, false).unwrap_or(0) as usize;
        let name: Vec<u16> = entry[..length.saturating_sub(2).min(64)]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        entry[66] == 2
            && matches!(
                String::from_utf16_lossy(&name).as_str(),
                "Workbook" | "Book"
            )
    })?;
    let size = uint(entry, 120, 4, false)? as usize;
    let regular = |start: u64, size: usize| {
        let mut offsets: Vec<usize> = sector_chain(&fat, start)
            .into_iter()
            .flat_map(|index| location(index)..location(index + 1))
            .collect();
        offsets.truncate(size);
        offsets
    };
    if size >= uint(bytes, 56, 4, false)? as usize {
        return Some(regular(uint(entry, 116, 4, false)?, size));
    }
    let root = directory
        .as_chunks::<128>()
        .0
        .iter()
        .find(|entry| entry[66] == 5)?;
    let container = regular(
        uint(root, 116, 4, false)?,
        uint(root, 120, 4, false)? as usize,
    );
    let mini_sector = 1usize << uint(bytes, 32, 2, false)?;
    let mini_fat: Vec<u32> = sector_chain(&fat, uint(bytes, 60, 4, false)?)
        .into_iter()
        .flat_map(|index| words(index).map(|word| word as u32))
        .collect();
    let mut offsets: Vec<usize> = sector_chain(&mini_fat, uint(entry, 116, 4, false)?)
        .into_iter()
        .flat_map(|index| index * mini_sector..(index + 1) * mini_sector)
        .filter_map(|at| container.get(at).copied())
        .collect();
    offsets.truncate(size);
    Some(offsets)
}

struct Walk<'a> {
    stream: &'a [u8],
    offsets: &'a [usize],
    total: usize,
}

impl Walk<'_> {
    fn mark(&self, found: &mut Vec<ValueRange>, at: usize, len: usize, reason: &'static str) {
        for stream_at in at..(at + len).min(self.offsets.len()) {
            push(found, self.offsets[stream_at], 1, self.total, reason);
        }
    }

    fn text(
        &self,
        found: &mut Vec<ValueRange>,
        at: usize,
        length_width: usize,
        end: usize,
    ) -> Option<()> {
        let length = uint(self.stream, at, length_width, false)? as usize;
        let width = 1 + usize::from(*self.stream.get(at + length_width)? & 1);
        let start = at + length_width + 1;
        self.mark(
            found,
            start,
            (length * width).min(end.saturating_sub(start)),
            TEXT,
        );
        Some(())
    }

    fn shared_strings(&self, found: &mut Vec<ValueRange>, chunks: &[(usize, usize)]) -> Option<()> {
        let mut chunk = 0;
        let mut at = chunks.first()?.0 + 8;
        let end_of = |chunk: usize| chunks[chunk].0 + chunks[chunk].1;
        let count = uint(self.stream, chunks[0].0 + 4, 4, false)? as usize;
        let skip = |chunk: &mut usize, at: &mut usize, mut count: usize| {
            while count > 0 {
                let room = end_of(*chunk) - *at;
                if count < room {
                    *at += count;
                    return Some(());
                }
                count -= room;
                *chunk += 1;
                *at = chunks.get(*chunk)?.0;
            }
            Some(())
        };
        for _ in 0..count {
            let length = uint(self.stream, at, 2, false)? as usize;
            let flags = *self.stream.get(at + 2)?;
            at += 3;
            let runs = if flags & 8 != 0 {
                let runs = uint(self.stream, at, 2, false)? as usize;
                at += 2;
                runs
            } else {
                0
            };
            let phonetic = if flags & 4 != 0 {
                let size = uint(self.stream, at, 4, false)? as usize;
                at += 4;
                size
            } else {
                0
            };
            let mut width = 1 + usize::from(flags & 1);
            let mut remaining = length;
            while remaining > 0 {
                let take = remaining.min((end_of(chunk) - at) / width);
                self.mark(found, at, take * width, TEXT);
                at += take * width;
                remaining -= take;
                if remaining > 0 {
                    chunk += 1;
                    at = chunks.get(chunk)?.0;
                    width = 1 + usize::from(*self.stream.get(at)? & 1);
                    at += 1;
                }
            }
            skip(&mut chunk, &mut at, 4 * runs + phonetic)?;
        }
        Some(())
    }
}

pub(super) fn xls(bytes: &[u8], found: &mut Vec<ValueRange>) -> Option<()> {
    let offsets = stream_offsets(bytes)?;
    let stream: Vec<u8> = offsets.iter().map(|at| bytes[*at]).collect();
    let walk = Walk {
        stream: &stream,
        offsets: &offsets,
        total: bytes.len(),
    };
    let record = |at: usize| {
        Some((
            uint(&stream, at, 2, false)?,
            uint(&stream, at + 2, 2, false)? as usize,
        ))
    };
    let mut unique = 0;
    let mut at = 0;
    while let Some((id, length)) = record(at) {
        let body = at + 4;
        let end = body + length;
        if end > stream.len() {
            break;
        }
        match id {
            0x0203 => walk.mark(found, body + 6, 8, NUMBER),
            0x027E => walk.mark(found, body + 6, 4, NUMBER),
            0x00BD => {
                for cell in 0..length.saturating_sub(6) / 6 {
                    walk.mark(found, body + 6 + 6 * cell, 4, NUMBER);
                }
            }
            0x00FD => {
                if let Some(index) = uint(&stream, body + 6, 4, false) {
                    for byte in 0..4 {
                        if (0..8).all(|bit| index ^ (1 << (8 * byte + bit)) < unique) {
                            walk.mark(found, body + 6 + byte as usize, 1, INDEX);
                        }
                    }
                }
            }
            0x0205 => walk.mark(found, body + 6, 1, NUMBER),
            0x0006 => {
                if stream.get(body + 12..body + 14) == Some(&[0xFF, 0xFF]) {
                    walk.mark(found, body + 8, 1, NUMBER);
                } else {
                    walk.mark(found, body + 6, 8, NUMBER);
                }
            }
            0x0204 => {
                walk.text(found, body + 6, 2, end);
            }
            0x0207 => {
                walk.text(found, body, 2, end);
            }
            0x0085 => {
                walk.text(found, body + 6, 1, end);
            }
            0x00FC => {
                unique = uint(&stream, body + 4, 4, false).unwrap_or(0);
                let mut chunks = vec![(body, length)];
                let mut next = end;
                while let Some((0x003C, size)) = record(next) {
                    chunks.push((next + 4, size));
                    next += 4 + size;
                }
                walk.shared_strings(found, &chunks);
            }
            _ => {}
        }
        at = end;
    }
    Some(())
}
