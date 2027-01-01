use std::fs::File;
use std::io::{BufReader, Read};

use super::layout::told;

const SUB_IFDS: u16 = 330;
const PLANES: u16 = 284;
const PIXELS: [(u16, u16); 2] = [(273, 279), (324, 325)];
const DETAILS: [u16; 3] = [34665, 34853, 40965];
const MOST_ENTRIES: u64 = u16::MAX as u64;
const MOST_DIRECTORIES: usize = 8;
const MOST_PARTS: usize = 1 << 20;
const MOST_PADDING: u64 = 3;

struct Tiff {
    file: BufReader<File>,
    place: u64,
    little: bool,
    end: u64,
    parts: Vec<(u64, u64)>,
}

struct Entry {
    tag: u16,
    kind: u16,
    count: u64,
    at: u64,
}

pub(super) fn is_one_picture(file: BufReader<File>, end: u64) -> Result<(), String> {
    let mut tiff = Tiff {
        file,
        place: 0,
        little: true,
        end,
        parts: Vec::new(),
    };
    tiff.uses(0, 8)?;
    tiff.little = match &tiff.array(0)? {
        b"II" => true,
        b"MM" => false,
        _ => return Err("it does not start like a file of this format".to_string()),
    };
    if tiff.short(2)? != 42 {
        return Err("it is not a plain TIFF file".to_string());
    }
    let first = tiff.long(4)?;
    let entries = tiff.directory(first)?;
    tiff.pixels(&entries)?;
    let mut directories = tiff.details(&entries)?;
    let mut read = 1;
    while let Some(at) = directories.pop() {
        read += 1;
        if read > MOST_DIRECTORIES {
            return Err("it has too many directories".to_string());
        }
        let entries = tiff.directory(at)?;
        directories.extend(tiff.details(&entries)?);
    }
    tiff.leaves_nothing_over()
}

impl Tiff {
    fn array<const N: usize>(&mut self, at: u64) -> Result<[u8; N], String> {
        let mut bytes = [0; N];
        let distance = at as i64 - self.place as i64;
        self.file.seek_relative(distance).map_err(told)?;
        self.file.read_exact(&mut bytes).map_err(told)?;
        self.place = at + N as u64;
        Ok(bytes)
    }

    fn short(&mut self, at: u64) -> Result<u16, String> {
        let bytes = self.array(at)?;
        Ok(match self.little {
            true => u16::from_le_bytes(bytes),
            false => u16::from_be_bytes(bytes),
        })
    }

    fn long(&mut self, at: u64) -> Result<u64, String> {
        let bytes = self.array(at)?;
        Ok(u64::from(match self.little {
            true => u32::from_le_bytes(bytes),
            false => u32::from_be_bytes(bytes),
        }))
    }

    fn uses(&mut self, start: u64, size: u64) -> Result<(), String> {
        let end = start + size;
        if end > self.end {
            return Err("a part of it runs past its end".to_string());
        }
        if self.parts.len() == MOST_PARTS {
            return Err("it has too many parts".to_string());
        }
        self.parts.push((start, end));
        Ok(())
    }

    fn directory(&mut self, at: u64) -> Result<Vec<Entry>, String> {
        let count = u64::from(self.short(at)?);
        self.uses(at, 2 + 12 * count + 4)?;
        if self.long(at + 2 + 12 * count)? != 0 {
            return Err("it holds a second picture".to_string());
        }
        (0..count.min(MOST_ENTRIES))
            .map(|number| self.entry(at + 2 + 12 * number))
            .collect()
    }

    fn details(&mut self, entries: &[Entry]) -> Result<Vec<u64>, String> {
        let mut places = Vec::new();
        for entry in entries {
            if entry.tag == SUB_IFDS {
                return Err("it holds a second picture".to_string());
            }
            if DETAILS.contains(&entry.tag) {
                places.push(self.number(entry)?);
            }
        }
        Ok(places)
    }

    fn pixels(&mut self, entries: &[Entry]) -> Result<(), String> {
        for entry in entries {
            if entry.tag == PLANES && self.number(entry)? != 1 {
                return Err("it keeps its colors in separate planes".to_string());
            }
        }
        for (places, sizes) in PIXELS {
            let find = |tag| entries.iter().find(|entry: &&Entry| entry.tag == tag);
            let (Some(places), Some(sizes)) = (find(places), find(sizes)) else {
                continue;
            };
            let (places, sizes) = (
                self.numbers(places, MOST_PARTS)?,
                self.numbers(sizes, MOST_PARTS)?,
            );
            for (place, size) in places.into_iter().zip(sizes) {
                self.uses(place, size)?;
            }
        }
        Ok(())
    }

    fn entry(&mut self, at: u64) -> Result<Entry, String> {
        let (tag, kind) = (self.short(at)?, self.short(at + 2)?);
        let count = self.long(at + 4)?;
        let size = count
            * match kind {
                1 | 2 | 6 | 7 | 129 => 1,
                3 | 8 => 2,
                4 | 9 | 11 | 13 => 4,
                5 | 10 | 12 => 8,
                _ => return Err("it has a value of an unknown kind".to_string()),
            };
        let mut place = at + 8;
        if size > 4 {
            place = self.long(place)?;
            self.uses(place, size)?;
        }
        Ok(Entry {
            tag,
            kind,
            count,
            at: place,
        })
    }

    fn number(&mut self, entry: &Entry) -> Result<u64, String> {
        match self.numbers(entry, 1)?[..] {
            [number] => Ok(number),
            _ => Err("a number in it is missing".to_string()),
        }
    }

    fn numbers(&mut self, entry: &Entry, most: usize) -> Result<Vec<u64>, String> {
        if entry.count > most as u64 {
            return Err("it has too many parts".to_string());
        }
        (0..entry.count.min(MOST_PARTS as u64))
            .map(|number| match entry.kind {
                3 => self.short(entry.at + 2 * number).map(u64::from),
                4 | 13 => self.long(entry.at + 4 * number),
                _ => Err("a place in it is not a whole number".to_string()),
            })
            .collect()
    }

    fn leaves_nothing_over(&mut self) -> Result<(), String> {
        let mut parts = std::mem::take(&mut self.parts);
        parts.sort_unstable();
        parts.push((self.end, self.end));
        let mut used = 0;
        for (start, end) in parts {
            let padding = start <= used + MOST_PADDING && start % 2 == 0;
            for unused in used..start {
                if !padding || self.array(unused)? != [0] {
                    return Err("it holds bytes that no part of it uses".to_string());
                }
            }
            used = used.max(end);
        }
        Ok(())
    }
}
