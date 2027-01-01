use std::collections::HashSet;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use super::record::{damaged, joliet_name, plain_name, Record, MIN_RECORD_BYTES, SECTOR};
use super::susp::{self, RockRidge};
use super::zisofs::{self, Form, Unpacker};
use super::{le16, le32};
use crate::archive::entry::{ContainerInfo, Entry, EntryKind, SpecialKind};
use crate::archive::error::{NameProblem, ReadError, Refusal};
use crate::archive::limits::{MAX_ENTRIES, MAX_NAME_BYTES};
use crate::archive::names::shown;
use crate::archive::notes::ArchiveNote;
use crate::archive::pipeline::EntryReader;
use crate::archive::stream_failure;
use crate::document_security::expansion_ceiling;

const DESCRIPTOR_START: u64 = 16;
const MAX_DESCRIPTORS: u64 = 32;
const MAX_EXTENTS: usize = 65_536;
const MAX_READ_BYTES: u64 = 64 * 1024;
const BUFFER_BYTES: usize = 64 * 1024;
const WORKING_BYTES: usize = 2 * BUFFER_BYTES + 128 * 1024 + zisofs::WORKING_BYTES;
const VISITED_BYTES: usize = 32;
const PRIMARY: u8 = 1;
const SUPPLEMENTARY: u8 = 2;
const TERMINATOR: u8 = 255;
const JOLIET_ESCAPES: [&[u8]; 3] = [b"%/@", b"%/C", b"%/E"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NameSet {
    Plain,
    Joliet,
    RockRidge,
}

impl NameSet {
    fn label(self) -> &'static str {
        match self {
            Self::Plain => "ISO 9660",
            Self::Joliet => "Joliet",
            Self::RockRidge => "Rock Ridge",
        }
    }
}

#[derive(Clone, Copy)]
struct Frame {
    position: u64,
    end: u64,
    prefix: usize,
}

struct Current {
    extents: Vec<(u64, u64)>,
    next: usize,
    left: u64,
    zisofs: Option<Unpacker>,
}

pub struct IsoReader {
    info: ContainerInfo,
    path: PathBuf,
    len: u64,
    names: NameSet,
    holds_udf: bool,
    susp_skip: usize,
    root: (u64, u64),
    dirs: BufReader<File>,
    areas: File,
    cursor: u64,
    stack: Vec<Frame>,
    prefix: Vec<u8>,
    visited: HashSet<u32>,
    walked: u64,
    directory_bytes: u64,
    continued: u64,
    pub(super) admitted: u64,
    body: Option<(File, Current)>,
    pending: Vec<(u64, u64)>,
    packed: Option<Form>,
    newest: Option<(Vec<u8>, u32)>,
}

fn read_at(
    reader: &mut BufReader<File>,
    cursor: &mut u64,
    position: u64,
    len: usize,
) -> Result<Vec<u8>, ReadError> {
    let delta = i64::try_from(position).unwrap_or(i64::MAX) - i64::try_from(*cursor).unwrap_or(0);
    reader.seek_relative(delta)?;
    *cursor = position;
    let mut bytes = Vec::new();
    reader
        .take(MAX_READ_BYTES.min(len as u64))
        .read_to_end(&mut bytes)
        .map_err(stream_failure)?;
    if bytes.len() != len {
        return Err(damaged("a directory is cut short"));
    }
    *cursor += len as u64;
    Ok(bytes)
}

impl IsoReader {
    pub fn open(path: &Path) -> Result<Self, ReadError> {
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();
        let info = ContainerInfo::new("ISO 9660");
        let mut primary = None;
        let mut joliet = None;
        let mut ended = false;
        let mut holds_udf = false;
        for index in 0..MAX_DESCRIPTORS {
            let mut sector = [0_u8; 2048];
            file.seek(SeekFrom::Start((DESCRIPTOR_START + index) * SECTOR))?;
            if read_up_to(&mut file, &mut sector)? < sector.len() {
                break;
            }
            if &sector[1..6] != b"CD001" {
                if index == 0 && (&sector[1..6] == b"BEA01" || &sector[1..6] == b"NSR02") {
                    return Err(ReadError::Unsupported(
                        "it is a UDF image without an ISO 9660 file system, which Iqleb does not read"
                            .to_string(),
                    ));
                }
                if index == 0 {
                    return Err(damaged("it has no volume descriptor"));
                }
                match &sector[1..6] {
                    b"BEA01" | b"BOOT2" => continue,
                    marker => {
                        holds_udf = marker == b"NSR02" || marker == b"NSR03";
                        break;
                    }
                }
            }
            if ended {
                continue;
            }
            match sector[0] {
                PRIMARY if primary.is_none() => primary = Some(sector),
                SUPPLEMENTARY
                    if joliet.is_none()
                        && JOLIET_ESCAPES
                            .iter()
                            .any(|escape| sector[88..91] == **escape) =>
                {
                    joliet = Some(sector);
                }
                TERMINATOR => ended = true,
                _ => {}
            }
        }
        let primary = primary.ok_or_else(|| damaged("it has no primary volume descriptor"))?;
        if le16(&primary, 128) != 2048 {
            return Err(ReadError::Unsupported(
                "it uses a logical block size other than 2,048 bytes, which Iqleb does not read"
                    .to_string(),
            ));
        }
        let root_of = |descriptor: &[u8; 2048]| {
            (
                (u64::from(le32(descriptor, 158)) + u64::from(descriptor[157])) * SECTOR,
                u64::from(le32(descriptor, 166)),
            )
        };
        let mut reader = Self {
            info,
            path: path.to_path_buf(),
            len,
            names: NameSet::Plain,
            holds_udf,
            susp_skip: 0,
            root: root_of(&primary),
            dirs: BufReader::with_capacity(BUFFER_BYTES, File::open(path)?),
            areas: file,
            cursor: 0,
            stack: Vec::new(),
            prefix: Vec::new(),
            visited: HashSet::new(),
            walked: 0,
            admitted: 0,
            directory_bytes: 0,
            continued: 0,
            body: None,
            pending: Vec::new(),
            packed: None,
            newest: None,
        };
        reader.check_directory(reader.root)?;
        let root_record = reader.first_record(reader.root.0)?;
        let rock_ridge = susp::has_susp(&root_record.system_use)
            && (joliet.is_none()
                || susp::parse(
                    &root_record.system_use,
                    &mut reader.areas,
                    len,
                    &mut reader.continued,
                )
                .map_or(true, |root| root.announced));
        if rock_ridge {
            reader.names = NameSet::RockRidge;
            reader.susp_skip = susp::skip_bytes(&root_record.system_use);
        } else if let Some(descriptor) = joliet {
            reader.names = NameSet::Joliet;
            reader.root = root_of(&descriptor);
            reader.check_directory(reader.root)?;
        }
        reader.survey()?;
        Ok(reader)
    }

    fn check_directory(&self, (position, size): (u64, u64)) -> Result<(), ReadError> {
        if position.saturating_add(size) > self.len || size == 0 {
            return Err(damaged("a directory lies beyond the end of the file"));
        }
        Ok(())
    }

    fn first_record(&mut self, position: u64) -> Result<Record, ReadError> {
        let length = read_at(&mut self.dirs, &mut self.cursor, position, 1)?[0];
        let bytes = read_at(
            &mut self.dirs,
            &mut self.cursor,
            position,
            usize::from(length),
        )?;
        Record::parse(&bytes, 0)
    }

    fn restart(&mut self) {
        self.stack.clear();
        self.stack.push(Frame {
            position: self.root.0,
            end: self.root.0 + self.root.1,
            prefix: 0,
        });
        self.prefix.clear();
        self.directory_bytes = self.root.1;
        self.continued = 0;
        self.visited.clear();
        self.newest = None;
        self.visited.insert((self.root.0 / SECTOR) as u32);
    }

    fn survey(&mut self) -> Result<(), ReadError> {
        self.restart();
        let mut entries = 0_u64;
        let mut bytes = 0_u64;
        while let Some(entry) = self.walk()? {
            entries += 1;
            if entry.has_body() {
                bytes = bytes.saturating_add(entry.size);
            }
            if entries > MAX_ENTRIES {
                break;
            }
        }
        self.info.declared_entries = Some(entries);
        self.info.declared_bytes = Some(bytes);
        self.restart();
        Ok(())
    }

    fn next_record(&mut self) -> Result<Option<Record>, ReadError> {
        loop {
            #[cfg(test)]
            super::WORK.with(|work| work.set(work.get() + 1));
            let Some(frame) = self.stack.last_mut() else {
                return Ok(None);
            };
            if frame.position >= frame.end {
                self.stack.pop();
                continue;
            }
            let (position, end) = (frame.position, frame.end);
            let length = usize::from(read_at(&mut self.dirs, &mut self.cursor, position, 1)?[0]);
            if length == 0 {
                let next = (position / SECTOR + 1) * SECTOR;
                if let Some(frame) = self.stack.last_mut() {
                    frame.position = next;
                }
                continue;
            }
            let room = (SECTOR - position % SECTOR) as usize;
            if length < MIN_RECORD_BYTES || length > room || position + length as u64 > end {
                return Err(damaged("a directory record is malformed"));
            }
            let bytes = read_at(&mut self.dirs, &mut self.cursor, position, length)?;
            if let Some(frame) = self.stack.last_mut() {
                frame.position = position + length as u64;
            }
            return Ok(Some(Record::parse(&bytes, self.susp_skip)?));
        }
    }

    fn walk(&mut self) -> Result<Option<Entry>, ReadError> {
        self.pending.clear();
        self.packed = None;
        loop {
            let Some(mut record) = self.next_record()? else {
                return Ok(None);
            };
            if record.is_self_or_parent() {
                continue;
            }
            if record.interleaved {
                return Err(ReadError::Unsupported(
                    "a file is stored interleaved, which Iqleb does not read".to_string(),
                ));
            }
            let mut extents = vec![(record.extent_bytes(), u64::from(record.size))];
            while record.continues() {
                let Some(next) = self.next_record()? else {
                    return Err(damaged("a multi-extent file ends before its last extent"));
                };
                if next.name != record.name || extents.len() >= MAX_EXTENTS {
                    return Err(damaged("a multi-extent file's records do not match"));
                }
                extents.push((next.extent_bytes(), u64::from(next.size)));
                record = next;
            }
            let size: u64 = extents.iter().map(|(_, len)| *len).sum();
            let rock = if self.names == NameSet::RockRidge {
                susp::parse(
                    &record.system_use,
                    &mut self.areas,
                    self.len,
                    &mut self.continued,
                )?
            } else {
                RockRidge::default()
            };
            if rock.relocated {
                continue;
            }
            let (stored_name, version) = match (self.names, rock.name.as_ref()) {
                (NameSet::RockRidge, Some(name)) => (name.clone(), None),
                (NameSet::Joliet, _) => joliet_name(&record.name)?,
                _ => plain_name(&record.name),
            };
            let parent = self.stack.last().map_or(0, |frame| frame.prefix);
            self.prefix.truncate(parent);
            self.prefix.extend_from_slice(&stored_name);
            if self.prefix.len() > MAX_NAME_BYTES {
                return Err(ReadError::Refused(Refusal::Name {
                    path: self.path.display().to_string(),
                    entry: shown(&self.prefix[..64.min(self.prefix.len())]),
                    problem: NameProblem::TooLong {
                        bytes: self.prefix.len(),
                        limit: MAX_NAME_BYTES,
                    },
                }));
            }
            let mut full = self.prefix.clone();
            let type_bits = rock.mode.map(|mode| mode & 0o170000);
            let directory_extent = match rock.child_link {
                Some(lba) => Some(self.linked_directory(lba)?),
                None if record.is_directory() => Some((record.extent_bytes(), size)),
                None => None,
            };
            if let Some(version) =
                version.filter(|_| !record.is_associated() && directory_extent.is_none())
            {
                match &self.newest {
                    Some((name, newest)) if *name == full && version < *newest => {
                        full.extend(format!(";{version}").bytes());
                    }
                    _ => self.newest = Some((full.clone(), version)),
                }
            }
            let kind = if let Some(extent) = directory_extent {
                self.descend(extent, full.len())?;
                let holder = parent == 0 && matches!(&full[..], b"rr_moved" | b".rr_moved");
                if holder && self.holds_only_relocated()? {
                    self.stack.pop();
                    continue;
                }
                EntryKind::Directory
            } else {
                match type_bits {
                    Some(0o120000) => EntryKind::Symlink {
                        target: rock.target.clone().unwrap_or_default(),
                    },
                    Some(0o020000) => EntryKind::Special(SpecialKind::CharDevice),
                    Some(0o060000) => EntryKind::Special(SpecialKind::BlockDevice),
                    Some(0o010000) => EntryKind::Special(SpecialKind::Fifo),
                    Some(0o140000) => EntryKind::Special(SpecialKind::Socket),
                    _ => EntryKind::File,
                }
            };
            let is_file = matches!(kind, EntryKind::File);
            if is_file {
                for (position, length) in &extents {
                    if *length > 0 && position.saturating_add(*length) > self.len {
                        return Err(damaged("a file lies beyond the end of the image"));
                    }
                }
            }
            let mut entry = Entry::new(full, kind, if is_file { size } else { 0 });
            entry.modified = rock.modified.or(record.recorded);
            entry.mode = rock.mode.map(|mode| mode & 0o7777);
            entry.owner = rock
                .uid_gid
                .map(|(uid, gid)| crate::archive::entry::Owner { uid, gid });
            if let Some(field) = rock.zisofs.filter(|_| is_file) {
                let form = Form::parse(&field)
                    .filter(|_| extents.len() == 1)
                    .ok_or_else(|| {
                        ReadError::Unsupported(format!(
                            "'{}' is stored with a form of zisofs compression that Iqleb does not read",
                            shown(&entry.name)
                        ))
                    })?;
                entry.size = u64::from(form.size);
                entry.compressed_size = Some(size);
                entry.method = "zisofs";
                self.packed = Some(form);
            }
            if is_file {
                self.pending = extents;
            }
            self.walked += 1;
            return Ok(Some(entry));
        }
    }

    fn linked_directory(&mut self, lba: u32) -> Result<(u64, u64), ReadError> {
        let position = u64::from(lba) * SECTOR;
        if position + MIN_RECORD_BYTES as u64 > self.len {
            return Err(damaged(
                "a relocated directory lies beyond the end of the file",
            ));
        }
        let record = self.first_record(position)?;
        Ok((position, u64::from(record.size)))
    }

    fn holds_only_relocated(&mut self) -> Result<bool, ReadError> {
        let last = self.stack.last().copied();
        let outer = std::mem::replace(&mut self.stack, last.into_iter().collect());
        let mut only = false;
        while let Some(record) = self.next_record()? {
            if record.is_self_or_parent() {
                continue;
            }
            only = susp::parse(
                &record.system_use,
                &mut self.areas,
                self.len,
                &mut self.continued,
            )?
            .relocated;
            if !only {
                break;
            }
        }
        self.stack = outer;
        Ok(only)
    }

    fn descend(&mut self, extent: (u64, u64), name_len: usize) -> Result<(), ReadError> {
        self.check_directory(extent)?;
        if !self.visited.insert((extent.0 / SECTOR) as u32) {
            return Err(damaged(
                "a directory is reachable twice, which makes the directory tree loop or fan out",
            ));
        }
        self.directory_bytes = self.directory_bytes.saturating_add(extent.1);
        if self.directory_bytes > self.len {
            return Err(damaged("it asks for far more reading than its size allows"));
        }
        self.prefix.push(b'/');
        self.stack.push(Frame {
            position: extent.0,
            end: extent.0 + extent.1,
            prefix: name_len + 1,
        });
        Ok(())
    }
}

fn read_up_to(reader: &mut impl Read, buf: &mut [u8]) -> Result<usize, ReadError> {
    let mut filled = 0;
    while filled < buf.len() {
        match reader.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(read) => filled += read,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) => return Err(stream_failure(error)),
        }
    }
    Ok(filled)
}

impl EntryReader for IsoReader {
    fn container(&self) -> &ContainerInfo {
        &self.info
    }

    fn next_entry(&mut self) -> Result<Option<Entry>, ReadError> {
        self.body = None;
        let entry = self.walk()?;
        if let Some(entry) = entry.as_ref().filter(|entry| entry.has_body()) {
            let extents = std::mem::take(&mut self.pending);
            self.admitted = extents.iter().fold(self.admitted, |sum, (_, length)| {
                sum.saturating_add(*length)
            });
            if self.admitted > expansion_ceiling(self.len, u64::MAX) {
                return Err(damaged("it asks for far more reading than its size allows"));
            }
            let left = entry.size;
            let zisofs = self.packed.map(|form| Unpacker::new(form, extents[0]));
            self.body = Some((
                File::open(&self.path)?,
                Current {
                    extents,
                    next: 0,
                    left,
                    zisofs,
                },
            ));
        }
        Ok(entry)
    }

    fn read_body(&mut self, buf: &mut [u8]) -> Result<usize, ReadError> {
        let Some((file, current)) = self.body.as_mut() else {
            return Ok(0);
        };
        if let Some(unpacker) = &mut current.zisofs {
            return unpacker.read(file, buf);
        }
        while current.left > 0 {
            let Some(&(position, length)) = current.extents.get(current.next) else {
                return Ok(0);
            };
            if length == 0 {
                current.next += 1;
                continue;
            }
            let want = buf.len().min(usize::try_from(length).unwrap_or(usize::MAX));
            file.seek(SeekFrom::Start(position))?;
            let read = file.read(&mut buf[..want]).map_err(stream_failure)?;
            if read == 0 {
                return Err(damaged("a file lies beyond the end of the image"));
            }
            current.extents[current.next] = (position + read as u64, length - read as u64);
            current.left -= read as u64;
            return Ok(read);
        }
        Ok(0)
    }

    fn working_set_bytes(&self) -> usize {
        WORKING_BYTES + self.visited.len() * VISITED_BYTES + self.stack.len() * 32
    }

    fn notes(&self) -> Vec<ArchiveNote> {
        let mut notes = vec![ArchiveNote::IsoNames {
            names: self.names.label(),
        }];
        if self.holds_udf {
            notes.push(ArchiveNote::UdfNotRead);
        }
        notes
    }
}
