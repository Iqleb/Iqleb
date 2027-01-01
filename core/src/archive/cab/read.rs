use std::fs::File;
use std::io::{BufReader, ErrorKind, Read, Seek, SeekFrom};
use std::path::Path;

use super::stream::{FolderStream, Method, WORKING_BYTES};
use super::{le16, le32};
use crate::archive::entry::{ContainerInfo, Entry, EntryKind};
use crate::archive::error::{ReadError, Refusal};
use crate::archive::names::shown;
use crate::archive::pipeline::EntryReader;
use crate::archive::stream_failure;
use crate::archive::zip::dos_time::from_dos;

const SIGNATURE: &[u8] = b"MSCF";
const HEADER_BYTES: usize = 36;
const FOLDER_BYTES: usize = 8;
const FILE_BYTES: usize = 16;
const BUFFER_BYTES: usize = 64 * 1024;
const MAX_NAME_BYTES: usize = 256;
const MAX_LABEL_BYTES: usize = 255;
const PREVIOUS_CABINET: u16 = 0x1;
const NEXT_CABINET: u16 = 0x2;
const HAS_RESERVE: u16 = 0x4;
const FIRST_SPANNING_FOLDER: u16 = 0xfffd;
const READ_ONLY: u16 = 0x1;
const EXECUTABLE: u16 = 0x40;

struct Folder {
    start: u64,
    blocks: u16,
    method: Method,
}

struct Record {
    name: Vec<u8>,
    size: u64,
    offset: u64,
    folder: u16,
    date: u16,
    time: u16,
    attributes: u16,
}

struct Current {
    folder: u16,
    offset: u64,
    remaining: u64,
}

pub struct CabReader {
    info: ContainerInfo,
    path: std::path::PathBuf,
    directory: BufReader<File>,
    folders: Vec<Folder>,
    data_reserve: u8,
    len: u64,
    remaining_files: u16,
    current: Option<Current>,
    stream: Option<(u16, FolderStream)>,
}

fn damaged(reason: &str) -> ReadError {
    ReadError::Damaged(format!("it is not a valid cabinet: {reason}"))
}

fn read_exact<const N: usize>(reader: &mut impl Read) -> Result<[u8; N], ReadError> {
    let mut buf = [0_u8; N];
    reader.read_exact(&mut buf).map_err(stream_failure)?;
    Ok(buf)
}

fn read_label(reader: &mut impl Read, max: usize) -> Result<Vec<u8>, ReadError> {
    let mut label = Vec::new();
    loop {
        let [byte] = read_exact::<1>(reader)?;
        if byte == 0 {
            return Ok(label);
        }
        if label.len() == max {
            return Err(damaged("a name is longer than the format allows"));
        }
        label.push(byte);
    }
}

fn method_of(compression: u16) -> Result<Method, ReadError> {
    let unsupported = |name: &str| {
        ReadError::Unsupported(format!(
            "a folder uses {name} compression, which Iqleb does not read; Iqleb reads cabinets that are stored or use MSZIP"
        ))
    };
    match compression & 0xf {
        0 => Ok(Method::Stored),
        1 => Ok(Method::Mszip),
        2 => Err(unsupported("Quantum")),
        3 => Err(unsupported("LZX")),
        other => Err(unsupported(&format!("an unknown (type {other})"))),
    }
}

impl CabReader {
    pub fn open(path: &Path) -> Result<Self, ReadError> {
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();
        let mut lead = [0_u8; 4];
        let info = ContainerInfo::new("CAB");
        file.read_exact(&mut lead)
            .map_err(|error| match error.kind() {
                ErrorKind::UnexpectedEof => damaged("it is shorter than a cabinet header"),
                _ => ReadError::Io(error),
            })?;
        let mut directory = BufReader::with_capacity(BUFFER_BYTES, File::open(path)?);
        let mut reader = Self {
            info,
            path: path.to_path_buf(),
            directory: BufReader::with_capacity(BUFFER_BYTES, File::open(path)?),
            folders: Vec::new(),
            data_reserve: 0,
            len,
            remaining_files: 0,
            current: None,
            stream: None,
        };
        if lead.starts_with(b"MZ") || lead == *b"\x7fELF" {
            reader.info.self_extracting = true;
            return Ok(reader);
        }
        if lead != SIGNATURE {
            return Err(damaged("it does not start with the MSCF signature"));
        }
        let header: [u8; HEADER_BYTES] = read_exact(&mut directory)?;
        let declared_len = u64::from(le32(&header, 8));
        let files_at = u64::from(le32(&header, 16));
        let folder_count = le16(&header, 26);
        let file_count = le16(&header, 28);
        let flags = le16(&header, 30);
        if header[25] != 1 {
            return Err(damaged("its format version is not 1"));
        }
        if declared_len > len {
            return Err(damaged("it is cut short"));
        }
        let mut folder_reserve = 0_u8;
        if flags & HAS_RESERVE != 0 {
            let reserve: [u8; 4] = read_exact(&mut directory)?;
            folder_reserve = reserve[2];
            reader.data_reserve = reserve[3];
            directory.seek_relative(i64::from(le16(&reserve, 0)))?;
        }
        let mut missing = Vec::new();
        for flag in [PREVIOUS_CABINET, NEXT_CABINET] {
            if flags & flag != 0 {
                missing.push(shown(&read_label(&mut directory, MAX_LABEL_BYTES)?));
                read_label(&mut directory, MAX_LABEL_BYTES)?;
            }
        }
        if !missing.is_empty() {
            return Err(ReadError::Refused(Refusal::CabinetSpan {
                path: path.display().to_string(),
                missing: missing.join(", "),
            }));
        }
        for _ in 0..folder_count {
            let fixed: [u8; FOLDER_BYTES] = read_exact(&mut directory)?;
            directory.seek_relative(i64::from(folder_reserve))?;
            let start = u64::from(le32(&fixed, 0));
            let blocks = le16(&fixed, 4);
            if start > len || (start == len && blocks > 0) {
                return Err(damaged("a folder starts beyond the end of the file"));
            }
            reader.folders.push(Folder {
                start,
                blocks,
                method: method_of(le16(&fixed, 6))?,
            });
        }
        if files_at >= len {
            return Err(damaged("its file list starts beyond the end of the file"));
        }
        directory.seek(SeekFrom::Start(files_at))?;
        let mut declared = 0_u64;
        let mut order = Order::default();
        for _ in 0..file_count {
            let record = read_record(&mut directory)?;
            if record.folder >= FIRST_SPANNING_FOLDER {
                return Err(ReadError::Refused(Refusal::CabinetSpan {
                    path: path.display().to_string(),
                    missing: format!("the cabinet holding the rest of '{}'", shown(&record.name)),
                }));
            }
            if usize::from(record.folder) >= reader.folders.len() {
                return Err(damaged("a file names a folder that does not exist"));
            }
            order.admit(&record)?;
            declared = declared.saturating_add(record.size);
        }
        directory.seek(SeekFrom::Start(files_at))?;
        reader.directory = directory;
        reader.remaining_files = file_count;
        reader.info.declared_entries = Some(u64::from(file_count));
        reader.info.declared_bytes = Some(declared);
        Ok(reader)
    }

    fn stream_for(&mut self, folder: u16) -> Result<&mut FolderStream, ReadError> {
        if self.stream.as_ref().is_none_or(|(open, _)| *open != folder) {
            let spec = &self.folders[usize::from(folder)];
            let file = BufReader::with_capacity(BUFFER_BYTES, File::open(&self.path)?);
            let data_left = self
                .stream
                .as_ref()
                .map_or(self.len, |(_, stream)| stream.data_left());
            self.stream = Some((
                folder,
                FolderStream::open(
                    file,
                    spec.start,
                    spec.blocks,
                    spec.method,
                    self.data_reserve,
                    data_left,
                )?,
            ));
        }
        self.stream
            .as_mut()
            .map(|(_, stream)| stream)
            .ok_or_else(|| damaged("a folder could not be opened"))
    }
}

#[derive(Default)]
struct Order {
    folder: u16,
    end: u64,
}

impl Order {
    fn admit(&mut self, record: &Record) -> Result<(), ReadError> {
        if record.folder < self.folder {
            return Err(damaged(
                "its files are not listed in folder order, which Iqleb does not read",
            ));
        }
        if record.folder > self.folder {
            self.folder = record.folder;
            self.end = 0;
        }
        if record.size == 0 {
            return Ok(());
        }
        if record.offset < self.end {
            return Err(damaged(
                "its files overlap or are not in folder order, which Iqleb does not read",
            ));
        }
        self.end = record.offset + record.size;
        Ok(())
    }
}

fn read_record(reader: &mut BufReader<File>) -> Result<Record, ReadError> {
    let fixed: [u8; FILE_BYTES] = read_exact(reader)?;
    Ok(Record {
        size: u64::from(le32(&fixed, 0)),
        offset: u64::from(le32(&fixed, 4)),
        folder: le16(&fixed, 8),
        date: le16(&fixed, 10),
        time: le16(&fixed, 12),
        attributes: le16(&fixed, 14),
        name: read_label(reader, MAX_NAME_BYTES)?,
    })
}

impl EntryReader for CabReader {
    fn container(&self) -> &ContainerInfo {
        &self.info
    }

    fn next_entry(&mut self) -> Result<Option<Entry>, ReadError> {
        self.current = None;
        if self.remaining_files == 0 {
            return Ok(None);
        }
        self.remaining_files -= 1;
        let record = read_record(&mut self.directory)?;
        let method = self.folders[usize::from(record.folder)].method;
        let mut entry = Entry::new(record.name, EntryKind::File, record.size);
        entry.method = method.name();
        entry.modified = from_dos(record.date, record.time);
        entry.zoneless_time = true;
        entry.mode = Some(
            if record.attributes & READ_ONLY != 0 {
                0o444
            } else {
                0o644
            } | if record.attributes & EXECUTABLE != 0 {
                0o111
            } else {
                0
            },
        );
        entry.backslash_separators = true;
        self.current = Some(Current {
            folder: record.folder,
            offset: record.offset,
            remaining: record.size,
        });
        Ok(Some(entry))
    }

    fn read_body(&mut self, buf: &mut [u8]) -> Result<usize, ReadError> {
        let Some(current) = self.current.as_ref().filter(|c| c.remaining > 0) else {
            return Ok(0);
        };
        let (folder, offset, remaining) = (current.folder, current.offset, current.remaining);
        let stream = self.stream_for(folder)?;
        if offset < stream.position() {
            return Err(damaged("a file starts before data already read"));
        }
        stream.skip(offset - stream.position())?;
        let want = buf
            .len()
            .min(usize::try_from(remaining).unwrap_or(usize::MAX));
        let read = stream.read(&mut buf[..want])?;
        if read == 0 {
            return Err(damaged("a file runs past the data its folder holds"));
        }
        if let Some(current) = self.current.as_mut() {
            current.offset += read as u64;
            current.remaining -= read as u64;
        }
        Ok(read)
    }

    fn working_set_bytes(&self) -> usize {
        WORKING_BYTES + 2 * BUFFER_BYTES
    }
}
