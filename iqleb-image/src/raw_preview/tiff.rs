// This product includes DNG technology under license by Adobe.
use std::collections::HashSet;
use std::io::{Read, Seek};

use image::metadata::Orientation;

use super::found::{self, Candidate, Found, Located, Span};
use super::refusal::{damaged, unsupported, Refusal};
use super::source::Source;

const IMAGE_WIDTH: u16 = 256;
const IMAGE_LENGTH: u16 = 257;
const COMPRESSION: u16 = 259;
const PHOTOMETRIC: u16 = 262;
const MAKE: u16 = 271;
const MODEL: u16 = 272;
const STRIP_OFFSETS: u16 = 273;
const ORIENTATION: u16 = 274;
const STRIP_BYTE_COUNTS: u16 = 279;
const SUB_IFDS: u16 = 330;
const JPEG_OFFSET: u16 = 513;
const JPEG_LENGTH: u16 = 514;
const EXIF_IFD: u16 = 34665;
const DATE_TIME: u16 = 306;
const GPS_IFD: u16 = 34853;
pub(crate) const CAMERA_DATA: [u16; 5] = [MAKE, MODEL, DATE_TIME, EXIF_IFD, GPS_IFD];
const COLOUR_SPACE: u16 = 0xA001;
const INTEROP_IFD: u16 = 0xA005;
const PIXEL_X: u16 = 0xA002;
const PIXEL_Y: u16 = 0xA003;
const INTEROP_INDEX: u16 = 1;
const DEFAULT_CROP_SIZE: u16 = 50720;
const ACTIVE_AREA: u16 = 50829;

const OLD_JPEG: u32 = 6;
const JPEG: u32 = 7;
const COLOUR_FILTER_ARRAY: u32 = 32803;
const LINEAR_RAW: u32 = 34892;

const SHORT: u16 = 3;
const LONG: u16 = 4;
const ASCII: u16 = 2;

pub(super) const MAX_DEPTH: u8 = 3;
pub(super) const MAX_DIRECTORIES: usize = 32;
pub(super) const MAX_ENTRIES: u64 = 1024;
pub(super) const MAX_TOTAL_ENTRIES: u64 = 8192;
const MAX_VALUES: u32 = 16;
const MAX_TEXT: u32 = 128;
const TICORAW_PROBE: u64 = 48;

#[derive(Clone, Copy)]
struct Entry {
    tag: u16,
    kind: u16,
    count: u32,
    field: [u8; 4],
}

struct Directory {
    entries: Vec<Entry>,
    next: u32,
}

impl Directory {
    fn entry(&self, tag: u16) -> Option<Entry> {
        self.entries.iter().copied().find(|entry| entry.tag == tag)
    }

    fn holds_camera_data(&self) -> bool {
        self.entries
            .iter()
            .any(|entry| CAMERA_DATA.contains(&entry.tag))
    }
}

pub(super) struct Reader<'a, R> {
    source: &'a mut Source<R>,
    big_endian: bool,
    base: u64,
    end: u64,
    visited: HashSet<u64>,
    directories: usize,
    entries: u64,
}

fn header_order(bytes: &[u8]) -> Option<bool> {
    let big_endian = match bytes.get(..2)? {
        b"II" => false,
        b"MM" => true,
        _ => return None,
    };
    let magic = bytes.get(2..4)?;
    let magic = if big_endian {
        u16::from_be_bytes([magic[0], magic[1]])
    } else {
        u16::from_le_bytes([magic[0], magic[1]])
    };
    (magic == 42).then_some(big_endian)
}

impl<'a, R: Read + Seek> Reader<'a, R> {
    pub(super) fn open(
        source: &'a mut Source<R>,
        base: u64,
        end: u64,
    ) -> Result<(Self, u64), Refusal> {
        let header = source
            .read(base, 8.min(end.saturating_sub(base)))
            .filter(|header| header.len() == 8)
            .ok_or_else(|| damaged("it is too short to hold a TIFF header"))?;
        let big_endian =
            header_order(&header).ok_or_else(|| damaged("it doesn't start with a TIFF header"))?;
        let reader = Reader {
            source,
            big_endian,
            base,
            end,
            visited: HashSet::new(),
            directories: 0,
            entries: 0,
        };
        let first = u64::from(reader.long(&header[4..8]));
        if first < 8 {
            return Err(damaged("its first directory starts inside the header"));
        }
        Ok((reader, first))
    }

    fn short(&self, bytes: &[u8]) -> u16 {
        let pair = [bytes[0], bytes[1]];
        if self.big_endian {
            u16::from_be_bytes(pair)
        } else {
            u16::from_le_bytes(pair)
        }
    }

    fn long(&self, bytes: &[u8]) -> u32 {
        let quad = [bytes[0], bytes[1], bytes[2], bytes[3]];
        if self.big_endian {
            u32::from_be_bytes(quad)
        } else {
            u32::from_le_bytes(quad)
        }
    }

    fn read(&mut self, offset: u64, length: u64) -> Option<Vec<u8>> {
        let start = self.base.checked_add(offset)?;
        if start.checked_add(length)? > self.end {
            return None;
        }
        self.source.read(start, length)
    }

    fn directory(&mut self, offset: u64) -> Result<Directory, Refusal> {
        if !self.visited.insert(offset) {
            return Err(damaged("its directories loop back on themselves"));
        }
        self.leaf(offset)
    }

    fn leaf(&mut self, offset: u64) -> Result<Directory, Refusal> {
        self.directories += 1;
        if self.directories > MAX_DIRECTORIES {
            return Err(damaged(format!(
                "it has more than {MAX_DIRECTORIES} directories"
            )));
        }
        let outside = || damaged("a directory runs past the end of the file");
        let count = self.read(offset, 2).ok_or_else(outside)?;
        let count = u64::from(self.short(&count));
        self.entries += count;
        if count > MAX_ENTRIES || self.entries > MAX_TOTAL_ENTRIES {
            return Err(damaged("its directories hold too many entries"));
        }
        let raw = self.read(offset + 2, count * 12 + 4).ok_or_else(outside)?;
        let entries = raw[..count as usize * 12]
            .as_chunks::<12>()
            .0
            .iter()
            .map(|chunk| Entry {
                tag: self.short(&chunk[0..2]),
                kind: self.short(&chunk[2..4]),
                count: self.long(&chunk[4..8]),
                field: [chunk[8], chunk[9], chunk[10], chunk[11]],
            })
            .collect();
        let next = self.long(&raw[count as usize * 12..]);
        Ok(Directory { entries, next })
    }

    fn values(&mut self, entry: Entry, limit: u32) -> Option<Vec<u32>> {
        let width = match entry.kind {
            SHORT => 2,
            LONG => 4,
            _ => return None,
        };
        let count = entry.count.min(limit);
        let bytes = u64::from(count) * width;
        let raw = if u64::from(entry.count) * width <= 4 {
            entry.field[..bytes as usize].to_vec()
        } else {
            self.read(u64::from(self.long(&entry.field)), bytes)?
        };
        Some(
            raw.chunks_exact(width as usize)
                .map(|chunk| {
                    if width == 2 {
                        u32::from(self.short(chunk))
                    } else {
                        self.long(chunk)
                    }
                })
                .collect(),
        )
    }

    fn number(&mut self, directory: &Directory, tag: u16) -> Option<u32> {
        let entry = directory.entry(tag)?;
        self.values(entry, 1)?.first().copied()
    }

    fn text(&mut self, directory: &Directory, tag: u16) -> String {
        let Some(entry) = directory.entry(tag).filter(|entry| entry.kind == ASCII) else {
            return String::new();
        };
        let length = u64::from(entry.count.min(MAX_TEXT));
        let raw = if entry.count <= 4 {
            Some(entry.field[..length as usize].to_vec())
        } else {
            self.read(u64::from(self.long(&entry.field)), length)
        };
        let raw = raw.unwrap_or_default();
        let end = raw.iter().position(|byte| *byte == 0).unwrap_or(raw.len());
        String::from_utf8_lossy(&raw[..end]).trim().to_string()
    }

    fn pair(&mut self, directory: &Directory, tags: (u16, u16)) -> Option<(u32, u32)> {
        let width = self.number(directory, tags.0)?;
        let height = self.number(directory, tags.1)?;
        (width > 0 && height > 0).then_some((width, height))
    }

    fn sub_directories(&mut self, directory: &Directory) -> Vec<u64> {
        directory
            .entry(SUB_IFDS)
            .and_then(|entry| self.values(entry, MAX_VALUES))
            .unwrap_or_default()
            .into_iter()
            .map(u64::from)
            .collect()
    }

    fn first_directory(&mut self, directory: &Directory, found: &mut Found) {
        found.camera_data = directory.holds_camera_data();
        found.make = self.text(directory, MAKE);
        found.model = self.text(directory, MODEL);
        found.orientation = self.orientation(directory);
        let mut recorded = self
            .number(directory, EXIF_IFD)
            .and_then(|offset| self.leaf(u64::from(offset)).ok())
            .and_then(|exif| self.pair(&exif, (PIXEL_X, PIXEL_Y)));
        if recorded.is_none() {
            recorded = directory
                .entry(DEFAULT_CROP_SIZE)
                .and_then(|entry| self.values(entry, 2))
                .and_then(|sizes| match sizes[..] {
                    [width, height] if width > 0 && height > 0 => Some((width, height)),
                    _ => None,
                });
        }
        if recorded.is_none() {
            recorded = directory
                .entry(ACTIVE_AREA)
                .and_then(|entry| self.values(entry, 4))
                .and_then(|area| match area[..] {
                    [top, left, bottom, right] if bottom > top && right > left => {
                        Some((right - left, bottom - top))
                    }
                    _ => None,
                });
        }
        found.recorded = recorded;
    }

    pub(super) fn identity(&mut self, first: u64, found: &mut Found) -> Result<(), Refusal> {
        let directory = self.directory(first)?;
        found.camera_data = directory.holds_camera_data();
        found.make = self.text(&directory, MAKE);
        found.model = self.text(&directory, MODEL);
        found.orientation = self.orientation(&directory);
        Ok(())
    }

    pub(super) fn recorded_size(&mut self, first: u64) -> Result<Option<(u32, u32)>, Refusal> {
        let directory = self.directory(first)?;
        Ok(self.pair(&directory, (PIXEL_X, PIXEL_Y)))
    }

    pub(super) fn holds_camera_data(&mut self, first: u64) -> Result<bool, Refusal> {
        Ok(self.directory(first)?.holds_camera_data())
    }

    pub(super) fn declares_other_colour_space(&mut self, first: u64) -> Result<bool, Refusal> {
        let directory = self.directory(first)?;
        let Some(exif) = self.number(&directory, EXIF_IFD) else {
            return Ok(false);
        };
        let exif = self.leaf(u64::from(exif))?;
        if self.number(&exif, COLOUR_SPACE) == Some(0xFFFF) {
            return Ok(true);
        }
        let Some(interop) = self.number(&exif, INTEROP_IFD) else {
            return Ok(false);
        };
        let interop = self.leaf(u64::from(interop))?;
        Ok(self.text(&interop, INTEROP_INDEX) == "R03")
    }

    fn orientation(&mut self, directory: &Directory) -> Option<Orientation> {
        self.number(directory, ORIENTATION)
            .and_then(|value| u8::try_from(value).ok())
            .and_then(Orientation::from_exif)
    }

    fn collect(&mut self, directory: &Directory, found: &mut Found) -> Result<(), Refusal> {
        let photometric = self.number(directory, PHOTOMETRIC);
        let compression = self.number(directory, COMPRESSION);
        let sensor = matches!(photometric, Some(COLOUR_FILTER_ARRAY | LINEAR_RAW));
        let jpeg_field = self
            .number(directory, JPEG_OFFSET)
            .zip(self.number(directory, JPEG_LENGTH));
        let strip = directory
            .entry(STRIP_OFFSETS)
            .zip(directory.entry(STRIP_BYTE_COUNTS))
            .filter(|(offsets, counts)| offsets.count == 1 && counts.count == 1)
            .and_then(|(offsets, counts)| {
                Some((self.values(offsets, 1)?[0], self.values(counts, 1)?[0]))
            });
        if sensor {
            if let Some(size) = self.pair(directory, (IMAGE_WIDTH, IMAGE_LENGTH)) {
                found.sensors.push(size);
            }
            if photometric == Some(COLOUR_FILTER_ARRAY) {
                if let Some((offset, length)) = strip {
                    let probe = u64::from(length).min(TICORAW_PROBE);
                    if let Some(head) = self.read(u64::from(offset), probe) {
                        found.high_efficiency |= head.windows(7).any(|w| w == b"INTOPIX");
                    }
                }
            }
        }
        let jpeg_strip = matches!(compression, Some(OLD_JPEG | JPEG)) && !sensor;
        let located = jpeg_field.or(strip.filter(|_| jpeg_strip));
        if let Some((offset, length)) = located {
            let span = Span {
                offset: self.base + u64::from(offset),
                length: u64::from(length),
            };
            if span.offset.saturating_add(span.length) > self.end {
                return Err(damaged("a preview runs past the end of the file"));
            }
            if let Some((size, components)) = found::jpeg_frame(self.source, span) {
                found.candidates.push(Candidate {
                    span,
                    size,
                    components,
                });
            }
        }
        Ok(())
    }

    pub(super) fn walk(&mut self, first: u64, found: &mut Found) -> Result<(), Refusal> {
        let mut pending = vec![(first, 0u8)];
        let mut at_first = true;
        while let Some((mut offset, depth)) = pending.pop() {
            loop {
                let directory = self.directory(offset)?;
                if std::mem::take(&mut at_first) {
                    self.first_directory(&directory, found);
                }
                self.collect(&directory, found)?;
                if depth < MAX_DEPTH {
                    for sub in self.sub_directories(&directory) {
                        pending.push((sub, depth + 1));
                    }
                }
                if directory.next == 0 {
                    break;
                }
                offset = u64::from(directory.next);
            }
        }
        Ok(())
    }
}

pub(super) fn locate<R: Read + Seek>(
    source: &mut Source<R>,
    fallback: &str,
) -> Result<Located, Refusal> {
    let end = source.length();
    let (mut reader, first) = Reader::open(source, 0, end)?;
    let mut found = Found::default();
    reader.walk(first, &mut found)?;
    let model = found.name(fallback);
    if found.high_efficiency {
        return Err(unsupported(
            &model,
            "stores its sensor data as Nikon High Efficiency NEF (TicoRAW), which Iqleb doesn't read",
        ));
    }
    found::finish(found, model)
}
