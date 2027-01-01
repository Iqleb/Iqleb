use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use flate2::Crc;

use super::coders::{plan, Plan, Planned, BUFFER_BYTES};
use super::filetime::from_filetime;
use super::header::{
    crc32, id, read_header, read_streams, Bytes, FileRecord, Folder, Held, START_HEADER_BYTES,
};
use super::SIGNATURE;
use crate::archive::entry::{
    ContainerInfo, Entry, EntryKind, Timestamp, READ_ONLY_ATTRIBUTE, READ_ONLY_MODE,
};
use crate::archive::error::ReadError;
use crate::archive::limits::{ArchiveLimits, MAX_ENTRIES};
use crate::archive::names::is_mac_metadata;
use crate::archive::pipeline::EntryReader;
use crate::archive::stream_failure;
use crate::convert::resources::memory_share;

const MAX_PACKED_HEADER_BYTES: u64 = 64 << 20;
const MAX_HEADER_BYTES: u64 = 128 << 20;
const MAX_HEADER_DICTIONARY: u64 = 64 << 20;
const MAX_HEADER_LEVELS: usize = 4;
const MAX_SYMLINK_TARGET_BYTES: u64 = 4096;
const HEADER_GROWTH: usize = 2;
const WORKING_BYTES: usize = 3 * BUFFER_BYTES + 64 * 1024;
const UNIX_EXTENSION: u32 = 0x8000;
const DIRECTORY_ATTRIBUTE: u32 = 0x10;
const TYPE_MASK: u32 = 0o170_000;
const TYPE_DIRECTORY: u32 = 0o040_000;
const TYPE_SYMLINK: u32 = 0o120_000;

struct Slot {
    folder: usize,
    index: usize,
}

struct Active {
    folder: usize,
    decoder: Option<Box<dyn Read>>,
    debt: u64,
}

struct Body {
    remaining: u64,
    crc: Crc,
    expected: Option<u32>,
}

pub struct SevenZReader {
    info: ContainerInfo,
    path: PathBuf,
    folders: Vec<Folder>,
    plans: Vec<Option<Plan>>,
    files: Vec<FileRecord>,
    slots: Vec<Slot>,
    next_file: usize,
    next_slot: usize,
    active: Option<Active>,
    body: Option<Body>,
    retained_bytes: usize,
    decoder_bytes: usize,
}

fn plans_for(folders: &[Folder]) -> Result<(Vec<Option<Plan>>, bool), ReadError> {
    let mut encrypted = false;
    let plans = folders
        .iter()
        .map(|folder| {
            Ok(match plan(folder)? {
                Planned::Encrypted => {
                    encrypted = true;
                    None
                }
                Planned::Ready(plan) => Some(plan),
            })
        })
        .collect::<Result<Vec<_>, ReadError>>()?;
    Ok((plans, encrypted))
}

fn is_volume(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase());
    name.is_some_and(|name| {
        name.rsplit_once('.').is_some_and(|(stem, number)| {
            stem.ends_with(".7z")
                && number.len() >= 3
                && number.bytes().all(|byte| byte.is_ascii_digit())
        })
    })
}

fn read_exact_at(file: &mut File, at: u64, len: u64) -> Result<Vec<u8>, ReadError> {
    file.seek(SeekFrom::Start(at))?;
    let mut data = Vec::new();
    file.take(len.min(MAX_PACKED_HEADER_BYTES))
        .read_to_end(&mut data)?;
    if data.len() as u64 != len {
        return Err(ReadError::Damaged(
            "it is damaged or cut short (the header is incomplete)".to_string(),
        ));
    }
    Ok(data)
}

fn decode_header(
    file_path: &Path,
    folder: &Folder,
    plan: &Plan,
    held: &mut Held,
) -> Result<Vec<u8>, ReadError> {
    if folder.unpack_size() > MAX_HEADER_BYTES {
        return Err(ReadError::Unsupported(
            "its header unpacks to more than the 128 MiB Iqleb reads".to_string(),
        ));
    }
    if plan.dictionary() > MAX_HEADER_DICTIONARY {
        return Err(ReadError::Unsupported(
            "its header declares a dictionary above the 64 MiB Iqleb allows for headers"
                .to_string(),
        ));
    }
    held.add(folder.unpack_size() as usize, HEADER_GROWTH)?;
    held.add(1, usize::try_from(plan.memory()).unwrap_or(usize::MAX))?;
    let mut source = File::open(file_path)?;
    source.seek(SeekFrom::Start(folder.pack_offset))?;
    let input = BufReader::with_capacity(BUFFER_BYTES, source).take(folder.pack_size);
    let mut decoder = plan.open(input)?;
    let mut data = Vec::new();
    (&mut decoder)
        .take(folder.unpack_size().min(MAX_HEADER_BYTES))
        .read_to_end(&mut data)
        .map_err(stream_failure)?;
    if data.len() as u64 != folder.unpack_size()
        || folder.crc.is_some_and(|crc| crc != crc32(&data))
    {
        return Err(ReadError::Damaged(
            "it is damaged (the header fails its CRC-32 check)".to_string(),
        ));
    }
    Ok(data)
}

impl SevenZReader {
    pub fn open(path: &Path, limits: &ArchiveLimits) -> Result<Self, ReadError> {
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();
        let mut lead = Vec::new();
        (&mut file).take(6).read_to_end(&mut lead)?;
        let mut info = ContainerInfo::new("7z");
        info.self_extracting = lead.starts_with(b"MZ") || lead.starts_with(b"\x7fELF");
        info.multi_volume = is_volume(path);
        let mut reader = Self {
            info,
            path: path.to_path_buf(),
            folders: Vec::new(),
            plans: Vec::new(),
            files: Vec::new(),
            slots: Vec::new(),
            next_file: 0,
            next_slot: 0,
            active: None,
            body: None,
            retained_bytes: 0,
            decoder_bytes: 0,
        };
        if reader.info.self_extracting || reader.info.multi_volume {
            return Ok(reader);
        }
        if lead != SIGNATURE {
            return Err(ReadError::Damaged(
                "it is not a 7z archive (the signature is missing)".to_string(),
            ));
        }
        let held = Held {
            path: path.display().to_string(),
            bytes: 0,
            limit: limits.memory_bytes.unwrap_or_else(memory_share),
        };
        reader.load(&mut file, len, held)?;
        Ok(reader)
    }

    fn load(&mut self, file: &mut File, len: u64, mut held: Held) -> Result<(), ReadError> {
        let start = read_exact_at(file, 0, START_HEADER_BYTES)?;
        if start[6] != 0 {
            return Err(ReadError::Unsupported(format!(
                "it is 7z format version {}, which Iqleb does not read",
                start[6]
            )));
        }
        if crc32(&start[12..32]) != u32::from_le_bytes(start[8..12].try_into().unwrap_or_default())
        {
            return Err(ReadError::Damaged(
                "it is damaged (the start header fails its CRC-32 check)".to_string(),
            ));
        }
        let offset = u64::from_le_bytes(start[12..20].try_into().unwrap_or_default());
        let size = u64::from_le_bytes(start[20..28].try_into().unwrap_or_default());
        let header_crc = u32::from_le_bytes(start[28..32].try_into().unwrap_or_default());
        self.info.declared_entries = Some(0);
        self.info.declared_bytes = Some(0);
        if size == 0 {
            return Ok(());
        }
        if size > MAX_PACKED_HEADER_BYTES {
            return Err(ReadError::Unsupported(
                "its header is larger than the 64 MiB Iqleb reads".to_string(),
            ));
        }
        let at = offset
            .checked_add(START_HEADER_BYTES)
            .filter(|at| at.saturating_add(size) <= len)
            .ok_or_else(|| {
                ReadError::Damaged("it is damaged or cut short (the header is missing)".to_string())
            })?;
        held.add(size as usize, HEADER_GROWTH)?;
        let mut data = read_exact_at(file, at, size)?;
        if crc32(&data) != header_crc {
            return Err(ReadError::Damaged(
                "it is damaged (the header fails its CRC-32 check)".to_string(),
            ));
        }
        for _ in 0..MAX_HEADER_LEVELS {
            let mut bytes = Bytes::charged(&data, held);
            let next = match bytes.number()? {
                id::HEADER => {
                    let before = bytes.held.bytes;
                    let parsed = read_header(&mut bytes, START_HEADER_BYTES, len)?;
                    self.retained_bytes = bytes.held.bytes - before;
                    return self.adopt(parsed);
                }
                id::ENCODED_HEADER => {
                    let streams = read_streams(&mut bytes, START_HEADER_BYTES, len)?;
                    let folder = streams.folders.first().ok_or_else(|| {
                        ReadError::Damaged("its header is damaged (no header stream)".to_string())
                    })?;
                    match plan(folder)? {
                        Planned::Encrypted => {
                            self.info.encrypted_headers = true;
                            return Ok(());
                        }
                        Planned::Ready(plan) => {
                            decode_header(&self.path, folder, &plan, &mut bytes.held)?
                        }
                    }
                }
                _ => {
                    return Err(ReadError::Damaged(
                        "its header is damaged (unknown header type)".to_string(),
                    ))
                }
            };
            held = bytes.held;
            data = next;
        }
        Err(ReadError::Damaged(
            "its header is damaged (headers nest too deeply)".to_string(),
        ))
    }

    fn adopt(&mut self, parsed: super::header::Parsed) -> Result<(), ReadError> {
        self.info.declared_entries = Some(parsed.declared_files);
        if parsed.declared_files > MAX_ENTRIES {
            return Ok(());
        }
        self.info.mac_metadata_entries = parsed
            .files
            .iter()
            .filter(|file| is_mac_metadata(&file.name, &listed_kind(file)))
            .count() as u64;
        if parsed.files.iter().any(|file| file.anti) {
            return Err(ReadError::Unsupported(
                "it holds anti-items, which are deletion records from a 7z update; Iqleb does not convert them"
                    .to_string(),
            ));
        }
        let (plans, _) = plans_for(&parsed.folders)?;
        let mut declared = 0_u64;
        for (index, folder) in parsed.folders.iter().enumerate() {
            for (position, sub) in folder.subs.iter().enumerate() {
                declared = declared.checked_add(sub.size).ok_or_else(|| {
                    ReadError::Damaged("its header is damaged (sizes overflow)".to_string())
                })?;
                self.slots.push(Slot {
                    folder: index,
                    index: position,
                });
            }
        }
        self.info.declared_bytes = Some(declared);
        self.decoder_bytes = plans
            .iter()
            .flatten()
            .map(|plan| usize::try_from(plan.memory()).unwrap_or(usize::MAX))
            .max()
            .unwrap_or(0);
        self.folders = parsed.folders;
        self.plans = plans;
        self.files = parsed.files;
        Ok(())
    }

    fn open_decoder(&mut self) -> Result<(), ReadError> {
        let Some(active) = self.active.as_mut() else {
            return Ok(());
        };
        if active.decoder.is_none() {
            let plan = self.plans[active.folder].as_ref().ok_or_else(|| {
                ReadError::Unsupported("an encrypted entry cannot be read".to_string())
            })?;
            let folder = &self.folders[active.folder];
            let mut source = File::open(&self.path)?;
            source.seek(SeekFrom::Start(folder.pack_offset))?;
            let input = BufReader::with_capacity(BUFFER_BYTES, source).take(folder.pack_size);
            active.decoder = Some(plan.open(input)?);
        }
        if active.debt > 0 {
            if let Some(decoder) = active.decoder.as_mut() {
                let skipped = std::io::copy(&mut decoder.take(active.debt), &mut std::io::sink())
                    .map_err(stream_failure)?;
                if skipped != active.debt {
                    return Err(entry_short());
                }
            }
            active.debt = 0;
        }
        Ok(())
    }

    fn begin_body(&mut self, folder: usize, size: u64, expected: Option<u32>) {
        match &mut self.active {
            Some(active) if active.folder == folder => {}
            _ => {
                self.active = Some(Active {
                    folder,
                    decoder: None,
                    debt: 0,
                })
            }
        }
        self.body = Some(Body {
            remaining: size,
            crc: Crc::new(),
            expected,
        });
    }

    fn read_target(&mut self, size: u64) -> Result<Vec<u8>, ReadError> {
        if size > MAX_SYMLINK_TARGET_BYTES {
            return Err(ReadError::Damaged(
                "its header is damaged (a symbolic link target is too long)".to_string(),
            ));
        }
        let mut target = vec![0_u8; size.min(MAX_SYMLINK_TARGET_BYTES) as usize];
        let mut filled = 0;
        while filled < target.len() {
            let read = self.read_body(&mut target[filled..])?;
            if read == 0 {
                return Err(entry_short());
            }
            filled += read;
        }
        Ok(target)
    }
}

fn unix_mode(file: &FileRecord) -> Option<u32> {
    file.attributes
        .filter(|attributes| attributes & UNIX_EXTENSION != 0)
        .map(|attributes| attributes >> 16)
}

fn listed_kind(file: &FileRecord) -> EntryKind {
    let marked_directory = file.attributes.unwrap_or(0) & DIRECTORY_ATTRIBUTE != 0
        && unix_mode(file).is_some_and(|mode| mode & TYPE_MASK == TYPE_DIRECTORY);
    if file.empty_stream && (!file.empty_file || marked_directory) {
        EntryKind::Directory
    } else {
        EntryKind::File
    }
}

fn entry_short() -> ReadError {
    ReadError::Damaged("it is damaged or cut short (an entry ends early)".to_string())
}

impl EntryReader for SevenZReader {
    fn container(&self) -> &ContainerInfo {
        &self.info
    }

    fn next_entry(&mut self) -> Result<Option<Entry>, ReadError> {
        if let Some(body) = self.body.take() {
            if let Some(active) = &mut self.active {
                active.debt += body.remaining;
            }
        }
        let Some(file) = self.files.get(self.next_file) else {
            return Ok(None);
        };
        self.next_file += 1;
        let name = file.name.clone();
        let attributes = file.attributes.unwrap_or(0);
        let unix = unix_mode(file);
        let kind_bits = unix.map_or(0, |mode| mode & TYPE_MASK);
        let modified: Option<Timestamp> = file.modified.map(from_filetime);
        let mode = unix.map(|mode| mode & 0o7777);
        let mut entry = if file.empty_stream {
            Entry::new(name, listed_kind(file), 0)
        } else {
            let slot = &self.slots[self.next_slot];
            self.next_slot += 1;
            let (folder_index, position) = (slot.folder, slot.index);
            let folder = &self.folders[folder_index];
            let sub = &folder.subs[position];
            let (size, crc, packed) = (sub.size, sub.crc, folder.pack_size);
            let mut entry = Entry::new(name, EntryKind::File, size);
            entry.compressed_size = Some(packed);
            match &self.plans[folder_index] {
                Some(plan) => entry.method = plan.method.name(),
                None => {
                    entry.method = "aes";
                    entry.encrypted = true;
                }
            }
            self.begin_body(folder_index, size, crc);
            if kind_bits == TYPE_SYMLINK && !entry.encrypted {
                let target = self.read_target(size)?;
                entry.kind = EntryKind::Symlink { target };
                entry.size = 0;
                entry.compressed_size = None;
            }
            entry
        };
        entry.modified = modified;
        let read_only = entry.kind == EntryKind::File && attributes & READ_ONLY_ATTRIBUTE != 0;
        entry.mode = mode.or(read_only.then_some(READ_ONLY_MODE));
        Ok(Some(entry))
    }

    fn read_body(&mut self, buf: &mut [u8]) -> Result<usize, ReadError> {
        let Some(body) = self.body.as_ref() else {
            return Ok(0);
        };
        if body.remaining == 0 || buf.is_empty() {
            return Ok(0);
        }
        let want = buf
            .len()
            .min(usize::try_from(body.remaining).unwrap_or(usize::MAX));
        self.open_decoder()?;
        let decoder = self
            .active
            .as_mut()
            .and_then(|active| active.decoder.as_mut())
            .ok_or_else(entry_short)?;
        let read = decoder.read(&mut buf[..want]).map_err(stream_failure)?;
        if read == 0 {
            return Err(entry_short());
        }
        if let Some(body) = self.body.as_mut() {
            body.crc.update(&buf[..read]);
            body.remaining -= read as u64;
            if body.remaining == 0 && body.expected.is_some_and(|crc| crc != body.crc.sum()) {
                return Err(ReadError::Damaged(
                    "an entry fails its CRC-32 check".to_string(),
                ));
            }
        }
        Ok(read)
    }

    fn working_set_bytes(&self) -> usize {
        WORKING_BYTES + self.retained_bytes + self.decoder_bytes
    }
}

#[cfg(test)]
mod tests;
