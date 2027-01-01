use flate2::Crc;

use crate::archive::error::{ReadError, Refusal};
use crate::archive::limits::MAX_ENTRIES;

pub(crate) const SIGNATURE: [u8; 6] = [b'7', b'z', 0xbc, 0xaf, 0x27, 0x1c];
pub(super) const START_HEADER_BYTES: u64 = 32;
pub(super) const MAX_CODERS: u64 = 4;
const MAX_TABLE: usize = MAX_ENTRIES as usize;
const FOLDER_BYTES: usize = 768;
const STREAM_BYTES: usize = 96;
const PACK_BYTES: usize = 32;
const FILE_BYTES: usize = 128;
const NAME_GROWTH: usize = 2;
const PROPERTY_COPIES: usize = 2;

pub(super) mod id {
    pub const END: u64 = 0x00;
    pub const HEADER: u64 = 0x01;
    pub const ARCHIVE_PROPERTIES: u64 = 0x02;
    pub const ADDITIONAL_STREAMS: u64 = 0x03;
    pub const MAIN_STREAMS: u64 = 0x04;
    pub const FILES: u64 = 0x05;
    pub const PACK_INFO: u64 = 0x06;
    pub const UNPACK_INFO: u64 = 0x07;
    pub const SUBSTREAMS: u64 = 0x08;
    pub const SIZE: u64 = 0x09;
    pub const CRC: u64 = 0x0a;
    pub const FOLDER: u64 = 0x0b;
    pub const UNPACK_SIZES: u64 = 0x0c;
    pub const NUM_UNPACK_STREAMS: u64 = 0x0d;
    pub const EMPTY_STREAM: u64 = 0x0e;
    pub const EMPTY_FILE: u64 = 0x0f;
    pub const ANTI: u64 = 0x10;
    pub const NAMES: u64 = 0x11;
    pub const MODIFIED: u64 = 0x14;
    pub const ATTRIBUTES: u64 = 0x15;
    pub const ENCODED_HEADER: u64 = 0x17;
    pub const PADDING: u64 = 0x19;
}

#[cfg(test)]
mod section_tests;

pub(super) fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = Crc::new();
    crc.update(bytes);
    crc.sum()
}

fn damaged(what: &str) -> ReadError {
    ReadError::Damaged(format!("its header is damaged ({what})"))
}

#[cfg(test)]
thread_local! {
    static VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[derive(Default)]
struct Sections(u64);

impl Sections {
    fn enter(&mut self, kind: u64) -> Result<(), ReadError> {
        if kind == id::PADDING || kind >= u64::from(u64::BITS) {
            return Ok(());
        }
        let bit = 1 << kind;
        if self.0 & bit != 0 {
            return Err(damaged("a section appears twice"));
        }
        self.0 |= bit;
        Ok(())
    }
}

pub(super) struct Bytes<'a> {
    data: &'a [u8],
    at: usize,
    pub held: Held,
}

impl<'a> Bytes<'a> {
    pub(super) fn new(data: &'a [u8]) -> Self {
        Self::charged(data, Held::default())
    }

    pub(super) fn charged(data: &'a [u8], held: Held) -> Self {
        Self { data, at: 0, held }
    }

    pub(super) fn remaining(&self) -> usize {
        self.data.len() - self.at
    }

    pub(super) fn byte(&mut self) -> Result<u8, ReadError> {
        let byte = *self.data.get(self.at).ok_or_else(|| damaged("cut short"))?;
        self.at += 1;
        Ok(byte)
    }

    pub(super) fn take(&mut self, count: u64) -> Result<&'a [u8], ReadError> {
        let count = usize::try_from(count)
            .ok()
            .filter(|count| *count <= self.remaining())
            .ok_or_else(|| damaged("a field runs past the end"))?;
        let slice = &self.data[self.at..self.at + count];
        self.at += count;
        Ok(slice)
    }

    pub(super) fn u32(&mut self) -> Result<u32, ReadError> {
        Ok(u32::from_le_bytes(
            self.take(4)?.try_into().unwrap_or_default(),
        ))
    }

    pub(super) fn u64(&mut self) -> Result<u64, ReadError> {
        Ok(u64::from_le_bytes(
            self.take(8)?.try_into().unwrap_or_default(),
        ))
    }

    pub(super) fn number(&mut self) -> Result<u64, ReadError> {
        let first = self.byte()?;
        let mut mask = 0x80_u8;
        let mut value = 0_u64;
        for i in 0..8 {
            if first & mask == 0 {
                return Ok(value + (u64::from(first & (mask - 1)) << (8 * i)));
            }
            value |= u64::from(self.byte()?) << (8 * i);
            mask >>= 1;
        }
        Ok(value)
    }

    pub(super) fn count(&mut self, limit: u64) -> Result<usize, ReadError> {
        let count = self.number()?;
        if count > limit || count > self.remaining() as u64 {
            return Err(damaged("a count exceeds what the header can hold"));
        }
        Ok(count as usize)
    }

    fn bits(&mut self, count: usize) -> Result<Vec<bool>, ReadError> {
        let bytes = self.take(count.div_ceil(8) as u64)?;
        Ok((0..count.min(MAX_TABLE))
            .map(|i| bytes[i / 8] & (0x80 >> (i % 8)) != 0)
            .collect())
    }

    fn defined(&mut self, count: usize) -> Result<Vec<bool>, ReadError> {
        if self.byte()? != 0 {
            return Ok(vec![true; count.min(MAX_TABLE)]);
        }
        self.bits(count)
    }

    fn digests(&mut self, count: usize) -> Result<Vec<Option<u32>>, ReadError> {
        let defined = self.defined(count)?;
        defined
            .into_iter()
            .map(|set| set.then(|| self.u32()).transpose())
            .collect()
    }

    fn expect(&mut self, wanted: u64) -> Result<(), ReadError> {
        if self.number()? == wanted {
            Ok(())
        } else {
            Err(damaged("a section is out of order"))
        }
    }

    fn no_external(&mut self) -> Result<(), ReadError> {
        if self.byte()? == 0 {
            Ok(())
        } else {
            Err(ReadError::Unsupported(
                "it keeps header data in a separate stream, which Iqleb does not read".to_string(),
            ))
        }
    }
}

pub(super) struct Held {
    pub path: String,
    pub bytes: usize,
    pub limit: usize,
}

impl Default for Held {
    fn default() -> Self {
        Self {
            path: String::new(),
            bytes: 0,
            limit: usize::MAX,
        }
    }
}

impl Held {
    pub(super) fn add(&mut self, count: usize, each: usize) -> Result<(), ReadError> {
        self.bytes = self.bytes.saturating_add(count.saturating_mul(each));
        if self.bytes > self.limit {
            return Err(ReadError::Refused(Refusal::Memory {
                path: self.path.clone(),
                bytes: self.bytes,
                budget: self.limit,
            }));
        }
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub(super) struct Coder {
    pub id: u64,
    pub props: Vec<u8>,
    pub simple: bool,
}

#[derive(Debug, Clone)]
pub(super) struct Sub {
    pub size: u64,
    pub crc: Option<u32>,
}

#[derive(Debug, Clone)]
pub(super) struct Folder {
    pub coders: Vec<Coder>,
    pub bind_pairs: Vec<(u64, u64)>,
    pub packed: Vec<u64>,
    pub unpack_sizes: Vec<u64>,
    pub crc: Option<u32>,
    pub pack_offset: u64,
    pub pack_size: u64,
    pub subs: Vec<Sub>,
}

impl Folder {
    pub(super) fn output_coder(&self) -> usize {
        (0..self.coders.len())
            .find(|index| !self.bind_pairs.iter().any(|(_, out)| *out == *index as u64))
            .unwrap_or(0)
    }

    pub(super) fn unpack_size(&self) -> u64 {
        self.unpack_sizes
            .get(self.output_coder())
            .copied()
            .unwrap_or(0)
    }
}

pub(super) struct Streams {
    pub folders: Vec<Folder>,
}

pub(super) fn read_streams(
    bytes: &mut Bytes<'_>,
    base: u64,
    limit: u64,
) -> Result<Streams, ReadError> {
    let mut pack_pos = 0_u64;
    let mut pack_sizes: Vec<u64> = Vec::new();
    let mut folders: Vec<Folder> = Vec::new();
    let mut substreams = false;
    let mut sections = Sections::default();
    loop {
        let kind = bytes.number()?;
        sections.enter(kind)?;
        match kind {
            id::END => break,
            id::PACK_INFO => {
                pack_pos = bytes.number()?;
                let count = bytes.count(MAX_ENTRIES)?;
                bytes.held.add(count, PACK_BYTES)?;
                loop {
                    match bytes.number()? {
                        id::END => break,
                        id::SIZE => {
                            pack_sizes = (0..count.min(MAX_TABLE))
                                .map(|_| bytes.number())
                                .collect::<Result<_, _>>()?;
                        }
                        id::CRC => {
                            bytes.digests(count)?;
                        }
                        _ => return Err(damaged("an unknown pack property")),
                    }
                }
                if pack_sizes.len() != count {
                    return Err(damaged("pack sizes are missing"));
                }
            }
            id::UNPACK_INFO => folders = read_unpack_info(bytes)?,
            id::SUBSTREAMS => {
                substreams = true;
                read_substreams(bytes, &mut folders)?;
            }
            _ => return Err(damaged("an unknown streams property")),
        }
    }
    if !substreams {
        for folder in &mut folders {
            folder.subs = vec![Sub {
                size: folder.unpack_size(),
                crc: folder.crc,
            }];
        }
    }
    let mut offset = base
        .checked_add(pack_pos)
        .ok_or_else(|| damaged("a pack position overflows"))?;
    let mut next_pack = 0_usize;
    for folder in &mut folders {
        if folder.packed.len() != 1 {
            folder.pack_offset = offset;
            continue;
        }
        let size = *pack_sizes
            .get(next_pack)
            .ok_or_else(|| damaged("a folder has no pack stream"))?;
        next_pack += 1;
        folder.pack_offset = offset;
        folder.pack_size = size;
        offset = offset
            .checked_add(size)
            .filter(|end| *end <= limit)
            .ok_or_else(|| damaged("a pack stream runs past the end of the file"))?;
    }
    Ok(Streams { folders })
}

fn read_unpack_info(bytes: &mut Bytes<'_>) -> Result<Vec<Folder>, ReadError> {
    bytes.expect(id::FOLDER)?;
    let count = bytes.count(MAX_ENTRIES)?;
    bytes.held.add(count, FOLDER_BYTES)?;
    bytes.no_external()?;
    let mut folders = (0..count.min(MAX_TABLE))
        .map(|_| read_folder(bytes))
        .collect::<Result<Vec<_>, _>>()?;
    bytes.expect(id::UNPACK_SIZES)?;
    for folder in &mut folders {
        folder.unpack_sizes = (0..folder.coders.len().min(MAX_CODERS as usize))
            .map(|_| bytes.number())
            .collect::<Result<_, _>>()?;
    }
    loop {
        match bytes.number()? {
            id::END => break,
            id::CRC => {
                for (folder, crc) in folders.iter_mut().zip(bytes.digests(count)?) {
                    folder.crc = crc;
                }
            }
            _ => return Err(damaged("an unknown unpack property")),
        }
    }
    Ok(folders)
}

fn read_folder(bytes: &mut Bytes<'_>) -> Result<Folder, ReadError> {
    let coder_count = bytes.number()?;
    if coder_count == 0 || coder_count > MAX_CODERS {
        return Err(ReadError::Unsupported(format!(
            "it has a folder with {coder_count} coders; Iqleb reads one to {MAX_CODERS}"
        )));
    }
    let mut coders = Vec::new();
    let mut inputs = 0_u64;
    let mut outputs = 0_u64;
    for _ in 0..coder_count {
        let flags = bytes.byte()?;
        if flags & 0x80 != 0 {
            return Err(ReadError::Unsupported(
                "it uses a coder alternative Iqleb does not read".to_string(),
            ));
        }
        let id_bytes = bytes.take(u64::from(flags & 0x0f))?;
        if id_bytes.len() > 8 {
            return Err(damaged("a coder id is too long"));
        }
        let id = id_bytes
            .iter()
            .fold(0_u64, |value, byte| value << 8 | u64::from(*byte));
        let (ins, outs) = if flags & 0x10 != 0 {
            (bytes.number()?, bytes.number()?)
        } else {
            (1, 1)
        };
        if ins > MAX_CODERS || outs > MAX_CODERS {
            return Err(damaged("a coder has too many streams"));
        }
        let props = if flags & 0x20 != 0 {
            let props = bytes.number().and_then(|size| bytes.take(size))?;
            bytes.held.add(props.len(), PROPERTY_COPIES)?;
            props.to_vec()
        } else {
            Vec::new()
        };
        inputs += ins;
        outputs += outs;
        coders.push(Coder {
            id,
            props,
            simple: ins == 1 && outs == 1,
        });
    }
    if outputs == 0 || inputs < outputs - 1 {
        return Err(damaged("a folder's streams do not connect"));
    }
    let pair_count = outputs - 1;
    let bind_pairs = (0..pair_count.min(MAX_CODERS))
        .map(|_| Ok((bytes.number()?, bytes.number()?)))
        .collect::<Result<Vec<_>, ReadError>>()?;
    let packed_count = inputs - pair_count;
    let packed = if packed_count == 1 {
        let free = (0..inputs).find(|input| !bind_pairs.iter().any(|(bound, _)| bound == input));
        vec![free.ok_or_else(|| damaged("a folder has no packed input"))?]
    } else {
        (0..packed_count.min(MAX_CODERS))
            .map(|_| bytes.number())
            .collect::<Result<_, _>>()?
    };
    Ok(Folder {
        coders,
        bind_pairs,
        packed,
        unpack_sizes: Vec::new(),
        crc: None,
        pack_offset: 0,
        pack_size: 0,
        subs: Vec::new(),
    })
}

fn read_substreams(bytes: &mut Bytes<'_>, folders: &mut [Folder]) -> Result<(), ReadError> {
    let mut counts = vec![1_u64; folders.len().min(MAX_TABLE)];
    let mut marker = bytes.number()?;
    #[cfg(test)]
    VISITS.with(|visits| visits.set(visits.get() + folders.len()));
    if marker == id::NUM_UNPACK_STREAMS {
        for count in &mut counts {
            *count = bytes.number()?;
            if *count > MAX_ENTRIES {
                return Err(damaged("a folder holds too many streams"));
            }
        }
        marker = bytes.number()?;
    }
    let sizes_given = marker == id::SIZE;
    let streams = counts
        .iter()
        .fold(0_usize, |sum, count| sum.saturating_add(*count as usize));
    bytes.held.add(streams, STREAM_BYTES)?;
    for (folder, count) in folders.iter_mut().zip(&counts) {
        let total = folder.unpack_size();
        folder.subs.clear();
        if *count == 0 {
            continue;
        }
        if *count > 1 && !sizes_given {
            return Err(damaged("stream sizes are missing"));
        }
        let mut sum = 0_u64;
        for _ in 1..*count {
            let size = bytes.number()?;
            sum = sum
                .checked_add(size)
                .filter(|sum| *sum <= total)
                .ok_or_else(|| damaged("stream sizes exceed their folder"))?;
            folder.subs.push(Sub { size, crc: None });
        }
        folder.subs.push(Sub {
            size: total - sum,
            crc: None,
        });
    }
    if sizes_given {
        marker = bytes.number()?;
    }
    for folder in folders.iter_mut() {
        if folder.subs.len() == 1 {
            folder.subs[0].crc = folder.crc;
        }
    }
    let mut sections = Sections::default();
    loop {
        sections.enter(marker)?;
        match marker {
            id::END => break,
            id::CRC => {
                #[cfg(test)]
                VISITS.with(|visits| visits.set(visits.get() + folders.len()));
                let unknown: usize = folders
                    .iter()
                    .filter(|folder| !(folder.subs.len() == 1 && folder.crc.is_some()))
                    .map(|folder| folder.subs.len())
                    .sum();
                let mut digests = bytes.digests(unknown)?.into_iter();
                for folder in folders.iter_mut() {
                    if folder.subs.len() == 1 && folder.crc.is_some() {
                        continue;
                    }
                    for sub in &mut folder.subs {
                        sub.crc = digests.next().flatten();
                    }
                }
            }
            _ => return Err(damaged("an unknown substream property")),
        }
        marker = bytes.number()?;
    }
    Ok(())
}

#[derive(Debug)]
pub(super) struct FileRecord {
    pub name: Vec<u8>,
    pub empty_stream: bool,
    pub empty_file: bool,
    pub anti: bool,
    pub modified: Option<u64>,
    pub attributes: Option<u32>,
}

pub(super) struct Parsed {
    pub folders: Vec<Folder>,
    pub files: Vec<FileRecord>,
    pub declared_files: u64,
}

pub(super) fn read_header(
    bytes: &mut Bytes<'_>,
    base: u64,
    limit: u64,
) -> Result<Parsed, ReadError> {
    let mut parsed = Parsed {
        folders: Vec::new(),
        files: Vec::new(),
        declared_files: 0,
    };
    let mut sections = Sections::default();
    loop {
        let kind = bytes.number()?;
        sections.enter(kind)?;
        match kind {
            id::END => break,
            id::ARCHIVE_PROPERTIES => loop {
                if bytes.number()? == id::END {
                    break;
                }
                let size = bytes.number()?;
                bytes.take(size)?;
            },
            id::ADDITIONAL_STREAMS => {
                return Err(ReadError::Unsupported(
                    "it keeps additional header streams, which Iqleb does not read".to_string(),
                ))
            }
            id::MAIN_STREAMS => parsed.folders = read_streams(bytes, base, limit)?.folders,
            id::FILES => {
                let count = bytes.number()?;
                parsed.declared_files = count;
                if count > MAX_ENTRIES {
                    return Ok(parsed);
                }
                parsed.files = read_files(bytes, count as usize)?;
            }
            _ => return Err(damaged("an unknown header section")),
        }
    }
    let streamed = parsed
        .files
        .iter()
        .filter(|file| !file.empty_stream)
        .count();
    let substreams: usize = parsed.folders.iter().map(|folder| folder.subs.len()).sum();
    if parsed.declared_files <= MAX_ENTRIES && streamed != substreams {
        return Err(damaged("files and data streams do not match"));
    }
    Ok(parsed)
}

fn read_files(bytes: &mut Bytes<'_>, count: usize) -> Result<Vec<FileRecord>, ReadError> {
    if count > bytes.remaining().saturating_mul(8) {
        return Err(damaged("a file count exceeds what the header can hold"));
    }
    bytes.held.add(count, FILE_BYTES)?;
    let mut files: Vec<FileRecord> = (0..count.min(MAX_TABLE))
        .map(|_| FileRecord {
            name: Vec::new(),
            empty_stream: false,
            empty_file: false,
            anti: false,
            modified: None,
            attributes: None,
        })
        .collect();
    let mut empty_streams = 0_usize;
    let mut sections = Sections::default();
    #[cfg(test)]
    VISITS.with(|visits| visits.set(visits.get() + count));
    loop {
        let kind = bytes.number()?;
        if kind == id::END {
            break;
        }
        sections.enter(kind)?;
        #[cfg(test)]
        VISITS.with(|visits| visits.set(visits.get() + files.len()));
        let size = bytes.number()?;
        let mut body = Bytes::new(bytes.take(size)?);
        match kind {
            id::EMPTY_STREAM => {
                for (file, set) in files.iter_mut().zip(body.bits(count)?) {
                    file.empty_stream = set;
                    empty_streams += usize::from(set);
                }
            }
            id::EMPTY_FILE | id::ANTI => {
                let bits = body.bits(empty_streams)?;
                let targets = files.iter_mut().filter(|file| file.empty_stream);
                for (file, set) in targets.zip(bits) {
                    if kind == id::EMPTY_FILE {
                        file.empty_file = set;
                    } else {
                        file.anti = set;
                    }
                }
            }
            id::NAMES => {
                body.no_external()?;
                bytes.held.add(body.remaining(), NAME_GROWTH)?;
                for file in &mut files {
                    file.name = read_name(&mut body)?;
                }
            }
            id::MODIFIED => {
                let defined = body.defined(count)?;
                body.no_external()?;
                for (file, set) in files.iter_mut().zip(defined) {
                    file.modified = set.then(|| body.u64()).transpose()?;
                }
            }
            id::ATTRIBUTES => {
                let defined = body.defined(count)?;
                body.no_external()?;
                for (file, set) in files.iter_mut().zip(defined) {
                    file.attributes = set.then(|| body.u32()).transpose()?;
                }
            }
            _ => {}
        }
    }
    Ok(files)
}

fn read_name(body: &mut Bytes<'_>) -> Result<Vec<u8>, ReadError> {
    let mut units = Vec::new();
    loop {
        let pair = body.take(2).map_err(|_| damaged("a name has no end"))?;
        let unit = u16::from_le_bytes([pair[0], pair[1]]);
        if unit == 0 {
            break;
        }
        units.push(unit);
    }
    String::from_utf16(&units)
        .map(String::into_bytes)
        .map_err(|_| damaged("a name is not valid Unicode"))
}

#[cfg(test)]
mod memory_tests;
