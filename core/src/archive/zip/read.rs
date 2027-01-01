use std::fs::File;
use std::io::{BufReader, ErrorKind, Read, Seek, SeekFrom, Take};
use std::path::Path;

use flate2::read::DeflateDecoder;
use flate2::Crc;

use super::dos_time::from_dos;
use super::{
    le16, le32, le64, method_name, ARCHIVE_EXTRA_SIGNATURE, CENTRAL_SIGNATURE, EOCD_SIGNATURE,
    LOCAL_SIGNATURE, ZIP64_EOCD_SIGNATURE, ZIP64_LOCATOR_SIGNATURE,
};
use crate::archive::entry::{
    ContainerInfo, Entry, EntryKind, SpecialKind, Timestamp, READ_ONLY_ATTRIBUTE, READ_ONLY_MODE,
};
use crate::archive::error::ReadError;
use crate::archive::limits::MAX_ENTRIES;
use crate::archive::names::{is_mac_metadata, with_clear_separators};
use crate::archive::pipeline::EntryReader;
use crate::archive::sevenz::filetime::from_filetime;
use crate::archive::stream_failure;
use crate::document_security::expansion_ceiling;

const EOCD_BYTES: usize = 22;
const TAIL_BYTES: u64 = 22 + 0xffff;
const MAX_FIELD_BYTES: usize = 0xffff;
const CENTRAL_BYTES: usize = 46;
const LOCAL_BYTES: usize = 30;
const BUFFER_BYTES: usize = 64 * 1024;
const WORKING_BYTES: usize = 3 * BUFFER_BYTES + 64 * 1024;
const MAX_SYMLINK_TARGET_BYTES: u64 = 4096;
const DOS_HOSTS: [u8; 4] = [0, 6, 10, 14];
const UNIX_HOSTS: [u8; 2] = [3, 19];
const WRAPPED_COUNT: u64 = 1 << 16;
const START_OF_2038: i64 = 2_145_916_800;

struct Directory {
    start: u64,
    entries: u64,
    base: u64,
    multi_volume: bool,
}

struct Record {
    name: Vec<u8>,
    host: u8,
    flags: u16,
    method: u16,
    modified: Option<Timestamp>,
    zoneless_time: bool,
    crc: u32,
    compressed: u64,
    size: u64,
    external: u32,
    offset: u64,
}

enum Decoder {
    Stored(BufReader<Take<File>>),
    Deflate(Box<DeflateDecoder<BufReader<Take<File>>>>),
}

struct Body {
    decoder: Decoder,
    crc: Crc,
    expected: u32,
}

impl Body {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, ReadError> {
        let read = match &mut self.decoder {
            Decoder::Stored(reader) => reader.read(buf),
            Decoder::Deflate(reader) => reader.read(buf),
        }
        .map_err(stream_failure)?;
        self.crc.update(&buf[..read]);
        if read == 0 && self.crc.sum() != self.expected {
            return Err(ReadError::Damaged(
                "an entry fails its CRC-32 check".to_string(),
            ));
        }
        Ok(read)
    }
}

pub struct ZipReader {
    info: ContainerInfo,
    central: BufReader<File>,
    data: File,
    base: u64,
    remaining: u64,
    current: Option<Record>,
    body: Option<Body>,
    file_len: u64,
    admitted: u64,
}

impl ZipReader {
    pub fn open(path: &Path) -> Result<Self, ReadError> {
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();
        let mut lead = [0_u8; 4];
        let lead_len = read_up_to(&mut file, &mut lead)?;
        let lead = &lead[..lead_len];
        let directory = match locate(&mut file, len) {
            Err(ReadError::Damaged(_)) if lead == b"PK\x07\x08" => Directory {
                start: 0,
                entries: 0,
                base: 0,
                multi_volume: true,
            },
            located => located?,
        };
        let mut info = ContainerInfo::new("ZIP");
        info.multi_volume = directory.multi_volume;
        info.self_extracting = lead.starts_with(b"MZ") || lead == b"\x7fELF";
        info.declared_entries = Some(directory.entries);
        let mut reader = Self {
            info,
            central: BufReader::with_capacity(BUFFER_BYTES, File::open(path)?),
            data: file,
            base: directory.base,
            remaining: directory.entries,
            current: None,
            body: None,
            file_len: len,
            admitted: 0,
        };
        if reader.info.multi_volume || reader.info.self_extracting {
            return Ok(reader);
        }
        reader.central.seek(SeekFrom::Start(directory.start))?;
        let mut signature = [0_u8; 4];
        if directory.entries > 0 && read_up_to(&mut reader.central, &mut signature)? == 4 {
            reader.info.encrypted_headers = le32(&signature, 0) == ARCHIVE_EXTRA_SIGNATURE;
        }
        if reader.info.encrypted_headers || directory.entries > MAX_ENTRIES {
            return Ok(reader);
        }
        reader.central.seek(SeekFrom::Start(directory.start))?;
        let mut declared = 0_u64;
        for _ in 0..directory.entries {
            let record = read_record(&mut reader.central)?;
            let kind = entry_kind(&record);
            if matches!(kind, EntryKind::File) {
                declared = declared.saturating_add(record.size);
            }
            reader.info.mac_metadata_entries += u64::from(is_mac_metadata(&record.name, &kind));
        }
        reader.info.declared_bytes = Some(declared);
        reader.central.seek(SeekFrom::Start(directory.start))?;
        Ok(reader)
    }

    fn open_body(&mut self, record: &Record) -> Result<Body, ReadError> {
        self.admitted = self
            .admitted
            .saturating_add(record.compressed.min(self.file_len));
        if self.admitted > expansion_ceiling(self.file_len, u64::MAX) {
            return Err(damaged("it asks for far more reading than its size allows"));
        }
        let mut file = self.data.try_clone()?;
        let start = self
            .base
            .checked_add(record.offset)
            .ok_or_else(|| damaged("an entry starts beyond the end of the file"))?;
        file.seek(SeekFrom::Start(start))?;
        let mut header = [0_u8; LOCAL_BYTES];
        file.read_exact(&mut header).map_err(stream_failure)?;
        if le32(&header, 0) != LOCAL_SIGNATURE {
            return Err(damaged("an entry's local header is missing"));
        }
        let skip = i64::from(le16(&header, 26)) + i64::from(le16(&header, 28));
        file.seek(SeekFrom::Current(skip))?;
        let raw = BufReader::with_capacity(BUFFER_BYTES, file.take(record.compressed));
        let decoder = match record.method {
            0 if record.compressed != record.size => {
                return Err(damaged(
                    "a stored entry's compressed and uncompressed sizes differ",
                ))
            }
            0 => Decoder::Stored(raw),
            8 => Decoder::Deflate(Box::new(DeflateDecoder::new(raw))),
            method => {
                return Err(ReadError::Unsupported(format!(
                    "an entry uses the {} compression method, which Iqleb does not read; ZIP entries must be stored or deflated",
                    method_name(method)
                )))
            }
        };
        Ok(Body {
            decoder,
            crc: Crc::new(),
            expected: record.crc,
        })
    }

    fn symlink_target(&mut self, record: &Record) -> Result<Vec<u8>, ReadError> {
        let mut body = self.open_body(record)?;
        let mut target = Vec::new();
        let mut buf = [0_u8; 1024];
        loop {
            let read = body.read(&mut buf)?;
            if read == 0 {
                return Ok(target);
            }
            target.extend_from_slice(&buf[..read]);
            if target.len() as u64 > MAX_SYMLINK_TARGET_BYTES {
                return Err(damaged("a symbolic link target is longer than 4,096 bytes"));
            }
        }
    }
}

impl EntryReader for ZipReader {
    fn container(&self) -> &ContainerInfo {
        &self.info
    }

    fn next_entry(&mut self) -> Result<Option<Entry>, ReadError> {
        self.body = None;
        self.current = None;
        if self.remaining == 0 {
            return Ok(None);
        }
        self.remaining -= 1;
        let record = read_record(&mut self.central)?;
        let encrypted = record.flags & 1 != 0;
        let mut kind = entry_kind(&record);
        if let EntryKind::Symlink { target } = &mut kind {
            if !encrypted {
                *target = self.symlink_target(&record)?;
            }
        }
        let dos_host = DOS_HOSTS.contains(&record.host);
        let clear = with_clear_separators(&record.name);
        let holds_two_byte = dos_host && clear.contains(&b'\\');
        let name = if holds_two_byte {
            clear
        } else {
            record.name.clone()
        };
        let mut entry = Entry::new(name, kind, record.size);
        entry.compressed_size = Some(record.compressed);
        entry.method = method_name(record.method);
        entry.encrypted = encrypted;
        entry.modified = record.modified;
        entry.zoneless_time = record.zoneless_time;
        let read_only =
            dos_host && entry.kind == EntryKind::File && record.external & READ_ONLY_ATTRIBUTE != 0;
        entry.mode = unix_mode(&record)
            .map(|mode| mode & 0o7777)
            .or(read_only.then_some(READ_ONLY_MODE));
        entry.backslash_separators = dos_host && !holds_two_byte;
        if !entry.has_body() {
            entry.size = 0;
        }
        self.current = Some(record);
        Ok(Some(entry))
    }

    fn read_body(&mut self, buf: &mut [u8]) -> Result<usize, ReadError> {
        if self.body.is_none() {
            let Some(record) = self.current.take() else {
                return Ok(0);
            };
            self.body = Some(self.open_body(&record)?);
        }
        self.body.as_mut().map_or(Ok(0), |body| body.read(buf))
    }

    fn working_set_bytes(&self) -> usize {
        WORKING_BYTES
    }
}

fn damaged(reason: &str) -> ReadError {
    ReadError::Damaged(format!("it is not a valid ZIP archive: {reason}"))
}

fn read_up_to(reader: &mut impl Read, buf: &mut [u8]) -> Result<usize, ReadError> {
    let mut filled = 0;
    while filled < buf.len() {
        match reader.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(read) => filled += read,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(stream_failure(error)),
        }
    }
    Ok(filled)
}

fn read_at<const N: usize>(file: &mut File, offset: u64) -> Result<[u8; N], ReadError> {
    let mut buf = [0_u8; N];
    file.seek(SeekFrom::Start(offset))?;
    file.read_exact(&mut buf).map_err(stream_failure)?;
    Ok(buf)
}

fn locate(file: &mut File, len: u64) -> Result<Directory, ReadError> {
    let mut tail = vec![0_u8; len.min(TAIL_BYTES) as usize];
    let tail_len = tail.len();
    file.seek(SeekFrom::Start(len - tail_len as u64))?;
    file.read_exact(&mut tail).map_err(stream_failure)?;
    let candidates = || (0..=tail_len.saturating_sub(EOCD_BYTES)).rev();
    let is_eocd = |at: usize| tail_len >= EOCD_BYTES && le32(&tail, at) == EOCD_SIGNATURE;
    let at = candidates()
        .find(|&at| is_eocd(at) && at + EOCD_BYTES + usize::from(le16(&tail, at + 20)) == tail_len)
        .or_else(|| candidates().find(|&at| is_eocd(at)))
        .ok_or_else(|| damaged("it has no end-of-central-directory record"))?;
    let eocd = len - tail_len as u64 + at as u64;
    let mut multi_volume = le16(&tail, at + 4) != 0 || le16(&tail, at + 6) != 0;
    let mut entries = u64::from(le16(&tail, at + 10));
    let mut size = u64::from(le32(&tail, at + 12));
    let mut offset = u64::from(le32(&tail, at + 16));
    let mut end = eocd;
    if eocd >= 20 {
        let locator: [u8; 20] = read_at(file, eocd - 20)?;
        if le32(&locator, 0) == ZIP64_LOCATOR_SIGNATURE {
            multi_volume |= le32(&locator, 16) > 1;
            let declared = le64(&locator, 8);
            let fallback = (eocd - 20).checked_sub(56);
            let (position, record) = [Some(declared), fallback]
                .into_iter()
                .flatten()
                .filter(|position| position.checked_add(56).is_some_and(|end| end <= len))
                .find_map(|position| {
                    read_at::<56>(file, position)
                        .ok()
                        .filter(|record| le32(record, 0) == ZIP64_EOCD_SIGNATURE)
                        .map(|record| (position, record))
                })
                .ok_or_else(|| damaged("its ZIP64 end-of-central-directory record is missing"))?;
            multi_volume |= le32(&record, 16) != 0 || le32(&record, 20) != 0;
            entries = le64(&record, 32);
            size = le64(&record, 40);
            offset = le64(&record, 48);
            end = position;
        }
    }
    if multi_volume {
        return Ok(Directory {
            start: 0,
            entries,
            base: 0,
            multi_volume,
        });
    }
    let start = end
        .checked_sub(size)
        .ok_or_else(|| damaged("its central directory is larger than the file"))?;
    let base = start
        .checked_sub(offset)
        .ok_or_else(|| damaged("its central directory is not where the file says"))?;
    if entries > size / CENTRAL_BYTES as u64 {
        return Err(damaged(
            "it declares more entries than its central directory holds",
        ));
    }
    if end == eocd && size / CENTRAL_BYTES as u64 >= entries + WRAPPED_COUNT {
        let found = count_records(file, start, size)?;
        if found > MAX_ENTRIES || found % WRAPPED_COUNT == entries {
            entries = found;
        }
    }
    Ok(Directory {
        start,
        entries,
        base,
        multi_volume,
    })
}

fn count_records(file: &mut File, start: u64, size: u64) -> Result<u64, ReadError> {
    let mut reader = BufReader::with_capacity(BUFFER_BYTES, file);
    reader.seek(SeekFrom::Start(start))?;
    let (mut found, mut used) = (0, 0);
    while found <= MAX_ENTRIES && used + CENTRAL_BYTES as u64 <= size {
        let mut fixed = [0_u8; CENTRAL_BYTES];
        reader.read_exact(&mut fixed).map_err(stream_failure)?;
        if le32(&fixed, 0) != CENTRAL_SIGNATURE {
            break;
        }
        let variable: u64 = [28, 30, 32]
            .map(|at| u64::from(le16(&fixed, at)))
            .iter()
            .sum();
        reader.seek_relative(variable as i64)?;
        used += CENTRAL_BYTES as u64 + variable;
        found += u64::from(used <= size);
    }
    Ok(found)
}

fn read_record(reader: &mut BufReader<File>) -> Result<Record, ReadError> {
    let mut fixed = [0_u8; CENTRAL_BYTES];
    reader.read_exact(&mut fixed).map_err(stream_failure)?;
    if le32(&fixed, 0) != CENTRAL_SIGNATURE {
        return Err(damaged("a central directory record is missing"));
    }
    let mut name = vec![0_u8; usize::from(le16(&fixed, 28)).min(MAX_FIELD_BYTES)];
    reader.read_exact(&mut name).map_err(stream_failure)?;
    let mut extra = vec![0_u8; usize::from(le16(&fixed, 30)).min(MAX_FIELD_BYTES)];
    reader.read_exact(&mut extra).map_err(stream_failure)?;
    reader.seek_relative(i64::from(le16(&fixed, 32)))?;
    let mut record = Record {
        name,
        host: (le16(&fixed, 4) >> 8) as u8,
        flags: le16(&fixed, 8),
        method: le16(&fixed, 10),
        modified: from_dos(le16(&fixed, 14), le16(&fixed, 12)),
        zoneless_time: true,
        crc: le32(&fixed, 16),
        compressed: u64::from(le32(&fixed, 20)),
        size: u64::from(le32(&fixed, 24)),
        external: le32(&fixed, 38),
        offset: u64::from(le32(&fixed, 42)),
    };
    apply_extra(&mut record, &extra)?;
    Ok(record)
}

fn apply_extra(record: &mut Record, extra: &[u8]) -> Result<(), ReadError> {
    let mut unix_time = None;
    let mut ntfs_time = None;
    let mut stored_crc = None;
    let mut unicode_name = None;
    let mut at = 0;
    while at + 4 <= extra.len() {
        let id = le16(extra, at);
        let len = usize::from(le16(extra, at + 2));
        let field = extra
            .get(at + 4..at + 4 + len)
            .ok_or_else(|| damaged("an extra field runs past its record"))?;
        match id {
            0x0001 => {
                let mut values = field.as_chunks::<8>().0.iter().map(|chunk| le64(chunk, 0));
                for slot in [&mut record.size, &mut record.compressed, &mut record.offset] {
                    if *slot == 0xffff_ffff {
                        *slot = values
                            .next()
                            .ok_or_else(|| damaged("a ZIP64 extra field is too short"))?;
                    }
                }
            }
            0x5455 if field.len() >= 5 && field[0] & 1 != 0 => {
                let mut seconds = i64::from(le32(field, 1) as i32);
                let after_2037 = |time: Timestamp| time.seconds >= START_OF_2038;
                if seconds < 0 && record.modified.is_some_and(after_2037) {
                    seconds += 1 << 32;
                }
                unix_time = Some(Timestamp { seconds, nanos: 0 });
            }
            0x000a if field.len() >= 16 && le16(field, 4) == 1 && le16(field, 6) >= 8 => {
                ntfs_time = Some(le64(field, 8))
                    .filter(|ticks| *ticks != 0)
                    .map(from_filetime);
            }
            0x7075 if field.len() > 5 && field[0] == 1 => {
                let crc = *stored_crc.get_or_insert_with(|| {
                    #[cfg(test)]
                    super::WORK.with(|work| work.set(work.get() + record.name.len() as u64));
                    let mut crc = Crc::new();
                    crc.update(&record.name);
                    crc.sum()
                });
                if unicode_name.is_none() && crc == le32(field, 1) {
                    unicode_name = std::str::from_utf8(&field[5..]).ok();
                }
            }
            _ => {}
        }
        at += 4 + len;
    }
    if let Some(name) = unicode_name {
        record.name = name.into();
    }
    if let Some(time) = unix_time.or(ntfs_time) {
        record.modified = Some(time);
        record.zoneless_time = false;
    }
    Ok(())
}

fn unix_mode(record: &Record) -> Option<u32> {
    UNIX_HOSTS
        .contains(&record.host)
        .then_some(record.external >> 16)
        .filter(|mode| *mode != 0)
}

fn kind_bits(record: &Record) -> Option<u32> {
    unix_mode(record).map(|mode| mode & 0o170000)
}

fn special_with_body(record: &Record) -> bool {
    record.size > 0
        && matches!(
            kind_bits(record),
            Some(0o020000 | 0o060000 | 0o010000 | 0o140000)
        )
}

fn entry_kind(record: &Record) -> EntryKind {
    if is_directory(record) {
        return EntryKind::Directory;
    }
    match kind_bits(record) {
        Some(0o120000) => EntryKind::Symlink { target: Vec::new() },
        _ if special_with_body(record) => EntryKind::File,
        Some(0o020000) => EntryKind::Special(SpecialKind::CharDevice),
        Some(0o060000) => EntryKind::Special(SpecialKind::BlockDevice),
        Some(0o010000) => EntryKind::Special(SpecialKind::Fifo),
        Some(0o140000) => EntryKind::Special(SpecialKind::Socket),
        _ => EntryKind::File,
    }
}

fn is_directory(record: &Record) -> bool {
    record.name.ends_with(b"/")
        || (DOS_HOSTS.contains(&record.host) && with_clear_separators(&record.name).ends_with(b"/"))
        || kind_bits(record) == Some(0o040000)
        || (kind_bits(record).is_none() && record.external & 0x10 != 0)
}
