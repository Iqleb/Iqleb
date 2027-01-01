use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{self, BufReader, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use super::header::{checksum_matches, padding, parse_number, text, BLOCK};
use crate::archive::codec::Codec;
use crate::archive::entry::{ContainerInfo, Entry, EntryKind, Owner, SpecialKind, Timestamp};
use crate::archive::error::{ReadError, Refusal};
use crate::archive::limits::ArchiveLimits;
use crate::archive::names::key;
use crate::archive::notes::ArchiveNote;
use crate::archive::pipeline::EntryReader;
use crate::archive::stream_failure;
use crate::cancel::ConversionCancellation;
use crate::document_security::expansion_ceiling;

const BUFFER_BYTES: usize = 64 * 1024;
const WORKING_BYTES: usize = 3 * BUFFER_BYTES + 64 * 1024;
const MAX_META_BYTES: u64 = 1 << 20;
const FILE_OVERHEAD_BYTES: usize = 64;
const MAX_XATTR_BYTES: usize = 64 * 1024;
const MAX_RELINK_BYTES: u64 = crate::archive::limits::MAX_TOTAL_BYTES;

enum Stream {
    Plain(BufReader<File>),
    Filtered(Box<BufReader<Box<dyn Read>>>, usize),
    Spool(File),
}

struct LinkSpool {
    decoder: Stream,
    file: File,
    spooled: u64,
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Plain(reader) => reader.read(buf),
            Self::Filtered(reader, _) => reader.read(buf),
            Self::Spool(file) => file.read(buf),
        }
    }
}

impl Stream {
    fn open(path: &Path, filter: Option<Codec>, limits: &ArchiveLimits) -> Result<Self, ReadError> {
        Ok(match filter {
            Some(codec) => {
                let (decoder, window) = codec.open(path, limits, WORKING_BYTES, true)?;
                Self::Filtered(
                    Box::new(BufReader::with_capacity(BUFFER_BYTES, decoder)),
                    window,
                )
            }
            None => Self::Plain(BufReader::with_capacity(BUFFER_BYTES, File::open(path)?)),
        })
    }

    fn window(&self) -> usize {
        match self {
            Self::Plain(_) | Self::Spool(_) => 0,
            Self::Filtered(_, window) => *window,
        }
    }

    fn skip(&mut self, bytes: u64) -> io::Result<()> {
        match self {
            Self::Plain(reader) => {
                let bytes =
                    i64::try_from(bytes).map_err(|_| io::Error::from(ErrorKind::InvalidData))?;
                reader.seek(SeekFrom::Current(bytes))?;
                Ok(())
            }
            Self::Spool(file) => {
                let bytes =
                    i64::try_from(bytes).map_err(|_| io::Error::from(ErrorKind::InvalidData))?;
                file.seek(SeekFrom::Current(bytes))?;
                Ok(())
            }
            Self::Filtered(reader, _) => {
                let skipped = io::copy(&mut reader.by_ref().take(bytes), &mut io::sink())?;
                if skipped < bytes {
                    return Err(ErrorKind::UnexpectedEof.into());
                }
                Ok(())
            }
        }
    }
}

type Xattr = (Vec<u8>, Vec<u8>);

#[derive(Default, Clone)]
struct Xattrs {
    items: Vec<Xattr>,
    held: usize,
}

impl Xattrs {
    fn push(&mut self, item: Xattr) {
        self.held = self
            .held
            .saturating_add((item.0.len() + item.1.len()).max(1));
        if self.held <= MAX_XATTR_BYTES {
            self.items.push(item);
        }
    }

    fn extend(&mut self, other: Self) {
        for item in other.items {
            self.push(item);
        }
        self.held = self.held.max(other.held);
    }

    fn is_empty(&self) -> bool {
        self.held == 0
    }
}

#[derive(Default, Clone)]
struct Pax {
    path: Option<Vec<u8>>,
    cleared: BTreeSet<Vec<u8>>,
    linkpath: Option<Vec<u8>>,
    size: Option<u64>,
    mtime: Option<Timestamp>,
    uid: Option<u32>,
    gid: Option<u32>,
    xattrs: Xattrs,
    sparse: bool,
}

impl Pax {
    fn clear(&mut self, name: &[u8]) -> bool {
        match name {
            b"path" => self.path = None,
            b"linkpath" => self.linkpath = None,
            b"size" => self.size = None,
            b"mtime" => self.mtime = None,
            b"uid" => self.uid = None,
            b"gid" => self.gid = None,
            _ => return false,
        }
        self.cleared.insert(name.to_vec());
        true
    }

    fn inherited_bytes(&self, local: &Pax) -> u64 {
        let bytes = |name: &[u8], global: &Option<Vec<u8>>, own: &Option<Vec<u8>>| {
            if own.is_some() || local.cleared.contains(name) {
                0
            } else {
                global.as_ref().map_or(0, Vec::len)
            }
        };
        (bytes(b"path", &self.path, &local.path)
            + bytes(b"linkpath", &self.linkpath, &local.linkpath)
            + self.xattrs.held.min(MAX_XATTR_BYTES)) as u64
    }

    fn merged(&self, local: Pax) -> Pax {
        let cleared = local.cleared;
        let kept = |name: &[u8]| !cleared.contains(name);
        let mut xattrs = self.xattrs.clone();
        xattrs.extend(local.xattrs);
        Pax {
            cleared: BTreeSet::new(),
            path: local
                .path
                .or_else(|| self.path.as_ref().filter(|_| kept(b"path")).cloned()),
            linkpath: local.linkpath.or_else(|| {
                self.linkpath
                    .as_ref()
                    .filter(|_| kept(b"linkpath"))
                    .cloned()
            }),
            size: local.size.or(self.size.filter(|_| kept(b"size"))),
            mtime: local.mtime.or(self.mtime.filter(|_| kept(b"mtime"))),
            uid: local.uid.or(self.uid.filter(|_| kept(b"uid"))),
            gid: local.gid.or(self.gid.filter(|_| kept(b"gid"))),
            xattrs,
            sparse: self.sparse || local.sparse,
        }
    }
}

pub struct TarReader {
    info: ContainerInfo,
    path: PathBuf,
    filter: Option<Codec>,
    limits: ArchiveLimits,
    cancellation: ConversionCancellation,
    stream: Stream,
    file_len: Option<u64>,
    position: u64,
    first: Option<[u8; BLOCK]>,
    remaining: u64,
    skip_after: u64,
    link: Option<io::Take<Stream>>,
    files: BTreeMap<Vec<u8>, (u64, u64)>,
    files_bytes: usize,
    spool: Option<LinkSpool>,
    global: Pax,
    inherited: u64,
    extended: bool,
    done: bool,
    data_after_end: bool,
}

impl TarReader {
    pub fn open(path: &Path, gzip: bool) -> Result<Self, ReadError> {
        Self::open_filtered(
            path,
            gzip.then_some(Codec::Gzip),
            &ArchiveLimits::default(),
            &ConversionCancellation::new(),
        )
    }

    pub fn open_filtered(
        path: &Path,
        filter: Option<Codec>,
        limits: &ArchiveLimits,
        cancellation: &ConversionCancellation,
    ) -> Result<Self, ReadError> {
        let info = ContainerInfo::new(super::format_name(filter));
        let mut reader = Self {
            info,
            path: path.to_path_buf(),
            filter,
            limits: *limits,
            cancellation: cancellation.clone(),
            stream: Stream::open(path, filter, limits)?,
            file_len: filter
                .is_none()
                .then(|| std::fs::metadata(path).map(|m| m.len()))
                .transpose()?,
            position: 0,
            first: None,
            remaining: 0,
            skip_after: 0,
            link: None,
            files: BTreeMap::new(),
            files_bytes: 0,
            spool: None,
            global: Pax::default(),
            inherited: 0,
            extended: false,
            done: false,
            data_after_end: false,
        };
        reader.first = reader.read_block()?;
        reader.info.multi_volume = reader.first.is_some_and(|block| block[156] == b'M');
        Ok(reader)
    }

    fn failure(&self, error: io::Error) -> ReadError {
        match self.filter {
            Some(codec) => codec.failure(
                error,
                self.limits
                    .memory_bytes
                    .unwrap_or_else(crate::convert::resources::memory_share),
            ),
            None => stream_failure(error),
        }
    }

    fn read_block(&mut self) -> Result<Option<[u8; BLOCK]>, ReadError> {
        let mut block = [0_u8; BLOCK];
        let mut filled = 0;
        while filled < BLOCK {
            match self.stream.read(&mut block[filled..]) {
                Ok(0) => break,
                Ok(read) => filled += read,
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) => return Err(self.failure(error)),
            }
        }
        self.position += filled as u64;
        match filled {
            0 => Ok(None),
            BLOCK => Ok(Some(block)),
            _ => Err(damaged("it ends in the middle of a header")),
        }
    }

    fn next_block(&mut self) -> Result<Option<[u8; BLOCK]>, ReadError> {
        match self.first.take() {
            Some(block) => Ok(Some(block)),
            None => self.read_block(),
        }
    }

    fn skip(&mut self, bytes: u64) -> Result<(), ReadError> {
        if bytes == 0 {
            return Ok(());
        }
        self.stream
            .skip(bytes)
            .map_err(|error| self.failure(error))?;
        self.position = self.position.saturating_add(bytes);
        if self.file_len.is_some_and(|len| self.position > len) {
            return Err(damaged("it ends in the middle of an entry"));
        }
        Ok(())
    }

    fn finish(&mut self) -> Result<Option<Entry>, ReadError> {
        self.done = true;
        let ceiling = match self.filter {
            Some(_) => expansion_ceiling(
                std::fs::metadata(&self.path)?.len(),
                self.limits.tar_stream_cap(),
            ),
            None => u64::MAX,
        };
        let mut buffer = [0_u8; BUFFER_BYTES];
        let mut drained = 0_u64;
        loop {
            if self.cancellation.is_cancelled() {
                return Err(ReadError::Cancelled);
            }
            match self.stream.read(&mut buffer) {
                Ok(0) => return Ok(None),
                Ok(read) => {
                    drained += read as u64;
                    self.data_after_end |= buffer[..read].iter().any(|byte| *byte != 0);
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) => return Err(self.failure(error)),
            }
            if self.data_after_end && self.filter.is_none() {
                return Ok(None);
            }
            if drained > ceiling {
                return Err(ReadError::Refused(Refusal::TotalBytes {
                    path: self.path.display().to_string(),
                    bytes: self.position.saturating_add(drained),
                    limit: ceiling,
                }));
            }
        }
    }

    fn read_meta(&mut self, size: u64) -> Result<Vec<u8>, ReadError> {
        if size > MAX_META_BYTES {
            return Err(damaged("an extended header is larger than 1 MiB"));
        }
        let mut data = vec![0_u8; size.min(MAX_META_BYTES) as usize];
        self.stream
            .read_exact(&mut data)
            .map_err(|error| self.failure(error))?;
        self.position += size;
        self.skip(padding(size))?;
        Ok(data)
    }

    fn extend_spool(&mut self, spool: &mut LinkSpool, end: u64) -> Result<(), ReadError> {
        let mut buffer = [0_u8; BUFFER_BYTES];
        spool.file.seek(SeekFrom::Start(spool.spooled))?;
        while spool.spooled < end {
            if self.cancellation.is_cancelled() {
                return Err(ReadError::Cancelled);
            }
            let wanted = (end - spool.spooled).min(BUFFER_BYTES as u64) as usize;
            let read = match spool.decoder.read(&mut buffer[..wanted]) {
                Ok(0) => return Err(self.failure(ErrorKind::UnexpectedEof.into())),
                Ok(read) => read,
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(error) => return Err(self.failure(error)),
            };
            spool.file.write_all(&buffer[..read])?;
            spool.spooled += read as u64;
        }
        Ok(())
    }

    fn open_link(&mut self, offset: u64, size: u64) -> Result<io::Take<Stream>, ReadError> {
        if self.filter.is_none() {
            let mut stream = Stream::open(&self.path, self.filter, &self.limits)?;
            stream.skip(offset).map_err(|error| self.failure(error))?;
            return Ok(stream.take(size));
        }
        let end = offset.saturating_add(size);
        if end > MAX_RELINK_BYTES {
            return Err(ReadError::Unsupported(
                "its hard links point further than 64 GiB into the decompressed archive"
                    .to_string(),
            ));
        }
        let mut spool = match self.spool.take() {
            Some(spool) => spool,
            None => LinkSpool {
                decoder: Stream::open(&self.path, self.filter, &self.limits)?,
                file: crate::scratch::file()?,
                spooled: 0,
            },
        };
        let extended = self.extend_spool(&mut spool, end);
        let mut file = spool.file.try_clone()?;
        self.spool = Some(spool);
        extended?;
        file.seek(SeekFrom::Start(offset))?;
        Ok(Stream::Spool(file).take(size))
    }
}

impl EntryReader for TarReader {
    fn container(&self) -> &ContainerInfo {
        &self.info
    }

    fn next_entry(&mut self) -> Result<Option<Entry>, ReadError> {
        self.link = None;
        let pending = self.remaining.saturating_add(self.skip_after);
        self.remaining = 0;
        self.skip_after = 0;
        self.skip(pending)?;
        if self.done {
            return Ok(None);
        }
        let mut local = Pax::default();
        let mut long_name = None;
        let mut long_link = None;
        loop {
            let Some(block) = self.next_block()? else {
                return self.finish();
            };
            if block.iter().all(|byte| *byte == 0) {
                return self.finish();
            }
            if !checksum_matches(&block) {
                return Err(damaged(&format!(
                    "the header at byte {} fails its checksum",
                    self.position - BLOCK as u64
                )));
            }
            let size = parse_number(&block[124..136])
                .and_then(|size| u64::try_from(size).ok())
                .ok_or_else(|| damaged("an entry has an invalid size"))?;
            let flag = block[156];
            self.extended |= matches!(flag, b'x' | b'g');
            match flag {
                b'x' => {
                    let data = self.read_meta(size)?;
                    local = Pax::default();
                    parse_pax(&data, &mut local)?;
                    continue;
                }
                b'g' => {
                    let data = self.read_meta(size)?;
                    let mut global = Pax::default();
                    parse_pax(&data, &mut global)?;
                    self.global = global;
                    continue;
                }
                b'L' => {
                    long_name = Some(text(&self.read_meta(size)?).to_vec());
                    continue;
                }
                b'K' => {
                    long_link = Some(text(&self.read_meta(size)?).to_vec());
                    continue;
                }
                b'V' => {
                    self.skip(size + padding(size))?;
                    continue;
                }
                _ => {}
            }
            self.inherited = self
                .inherited
                .saturating_add(self.global.inherited_bytes(&local));
            if self.inherited > expansion_ceiling(self.position, u64::MAX) {
                return Err(damaged("it asks for far more reading than its size allows"));
            }
            let pax = self.global.merged(std::mem::take(&mut local));
            if pax.xattrs.held > MAX_XATTR_BYTES {
                return Err(damaged(
                    "an entry's extended attributes are larger than 64 KiB",
                ));
            }
            let posix = &block[257..263] == b"ustar\0";
            let name = pax.path.clone().or(long_name.take()).unwrap_or_else(|| {
                let prefix = text(&block[345..500]);
                let name = text(&block[0..100]);
                if posix && !prefix.is_empty() {
                    [prefix, b"/", name].concat()
                } else {
                    name.to_vec()
                }
            });
            let link = pax
                .linkpath
                .clone()
                .or(long_link.take())
                .unwrap_or_else(|| text(&block[157..257]).to_vec());
            if flag == b'S' || pax.sparse {
                return Err(ReadError::Unsupported(format!(
                    "the entry '{}' is a sparse file, which Iqleb does not convert",
                    String::from_utf8_lossy(&name)
                )));
            }
            if flag == b'M' {
                return Err(ReadError::Unsupported(
                    "it continues an entry from another volume of a multi-volume archive"
                        .to_string(),
                ));
            }
            let size = match flag {
                b'1' if !self.extended => 0,
                b'2'..=b'6' => 0,
                _ => pax.size.unwrap_or(size),
            };
            let kind = match flag {
                b'0' | 0 if name.ends_with(b"/") => EntryKind::Directory,
                b'0' | 0 | b'7' => EntryKind::File,
                b'1' => EntryKind::Hardlink { target: link },
                b'2' => EntryKind::Symlink { target: link },
                b'3' => EntryKind::Special(SpecialKind::CharDevice),
                b'4' => EntryKind::Special(SpecialKind::BlockDevice),
                b'5' | b'D' => EntryKind::Directory,
                b'6' => EntryKind::Special(SpecialKind::Fifo),
                other => {
                    return Err(ReadError::Unsupported(format!(
                        "the entry '{}' has TAR type '{}', which Iqleb does not convert",
                        String::from_utf8_lossy(&name),
                        char::from(other).escape_default()
                    )))
                }
            };
            let number = |range: std::ops::Range<usize>| {
                parse_number(&block[range]).ok_or_else(|| damaged("a header has an invalid number"))
            };
            let mut entry = Entry::new(name, kind, size);
            entry.mode = Some(number(100..108)? as u32 & 0o7777);
            let uid = pax
                .uid
                .map_or_else(|| number(108..116).map(|id| id as u32), Ok)?;
            let gid = pax
                .gid
                .map_or_else(|| number(116..124).map(|id| id as u32), Ok)?;
            entry.owner = Some(Owner { uid, gid });
            entry.modified = Some(pax.mtime.map_or_else(
                || number(136..148).map(|seconds| Timestamp { seconds, nanos: 0 }),
                Ok,
            )?);
            entry.xattrs = pax.xattrs.items;
            if let Some(codec) = self.filter {
                entry.method = codec.name();
            }
            match &entry.kind {
                EntryKind::File => {
                    self.files_bytes += entry.name.len() + FILE_OVERHEAD_BYTES;
                    self.files.insert(key(&entry.name), (self.position, size));
                    self.remaining = size;
                }
                EntryKind::Hardlink { target } => {
                    if let Some((offset, target_size)) = self.files.get(&key(target)).copied() {
                        entry.size = target_size;
                        self.link = Some(self.open_link(offset, target_size)?);
                        self.files_bytes += entry.name.len() + FILE_OVERHEAD_BYTES;
                        self.files.insert(key(&entry.name), (offset, target_size));
                    }
                    self.skip_after = size;
                }
                _ => {
                    entry.size = 0;
                    self.skip_after = size;
                }
            }
            self.skip_after = self.skip_after.saturating_add(padding(size));
            return Ok(Some(entry));
        }
    }

    fn read_body(&mut self, buf: &mut [u8]) -> Result<usize, ReadError> {
        if let Some(link) = &mut self.link {
            return link.read(buf).map_err(|error| self.failure(error));
        }
        let wanted = buf
            .len()
            .min(self.remaining.min(usize::MAX as u64) as usize);
        if wanted == 0 {
            return Ok(0);
        }
        let read = self
            .stream
            .read(&mut buf[..wanted])
            .map_err(|error| self.failure(error))?;
        if read == 0 {
            return Err(damaged("it ends in the middle of an entry"));
        }
        self.remaining -= read as u64;
        self.position += read as u64;
        Ok(read)
    }

    fn working_set_bytes(&self) -> usize {
        WORKING_BYTES + self.files_bytes + self.stream.window()
    }

    fn notes(&self) -> Vec<ArchiveNote> {
        self.data_after_end
            .then_some(ArchiveNote::DataAfterEnd)
            .into_iter()
            .collect()
    }
}

fn damaged(reason: &str) -> ReadError {
    ReadError::Damaged(format!("it is not a valid TAR archive: {reason}"))
}

fn parse_pax(data: &[u8], pax: &mut Pax) -> Result<(), ReadError> {
    let invalid = || damaged("an extended header record is malformed");
    let mut schily = Xattrs::default();
    let mut libarchive = Xattrs::default();
    let mut rest = data;
    while !rest.is_empty() {
        let space = rest
            .iter()
            .position(|byte| *byte == b' ')
            .ok_or_else(invalid)?;
        let len: usize = std::str::from_utf8(&rest[..space])
            .ok()
            .and_then(|digits| digits.parse().ok())
            .filter(|len| *len > space + 1 && *len <= rest.len())
            .ok_or_else(invalid)?;
        let record = &rest[space + 1..len];
        let record = record.strip_suffix(b"\n").ok_or_else(invalid)?;
        let equals = record
            .iter()
            .position(|byte| *byte == b'=')
            .ok_or_else(invalid)?;
        let (name, value) = (&record[..equals], &record[equals + 1..]);
        let number = || {
            std::str::from_utf8(value)
                .ok()
                .and_then(|text| text.parse::<u64>().ok())
                .ok_or_else(invalid)
        };
        rest = &rest[len..];
        if value.is_empty() && pax.clear(name) {
            continue;
        }
        match name {
            b"path" => pax.path = Some(value.to_vec()),
            b"linkpath" => pax.linkpath = Some(value.to_vec()),
            b"size" => {
                pax.size = Some(number()?).filter(|size| i64::try_from(*size).is_ok());
                if pax.size.is_none() {
                    return Err(invalid());
                }
            }
            b"uid" => pax.uid = Some(u32::try_from(number()?).map_err(|_| invalid())?),
            b"gid" => pax.gid = Some(u32::try_from(number()?).map_err(|_| invalid())?),
            b"mtime" => pax.mtime = Some(parse_time(value).ok_or_else(invalid)?),
            _ => {
                if let Some(attribute) = name.strip_prefix(b"SCHILY.xattr.") {
                    schily.push((attribute.to_vec(), value.to_vec()));
                } else if let Some(attribute) = name.strip_prefix(b"LIBARCHIVE.xattr.") {
                    libarchive.push(libarchive_xattr(attribute, value).ok_or_else(invalid)?);
                } else if name.starts_with(b"GNU.sparse.") {
                    pax.sparse = true;
                }
            }
        }
    }
    pax.xattrs.extend(if libarchive.is_empty() {
        schily
    } else {
        libarchive
    });
    Ok(())
}

fn libarchive_xattr(name: &[u8], value: &[u8]) -> Option<Xattr> {
    let mut decoded = Vec::new();
    let mut bytes = name.iter();
    while let Some(&byte) = bytes.next() {
        if byte == b'%' {
            let hex = [*bytes.next()?, *bytes.next()?];
            if !hex.iter().all(u8::is_ascii_hexdigit) {
                return None;
            }
            decoded.push(u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?);
        } else {
            decoded.push(byte);
        }
    }
    let mut text = std::str::from_utf8(value).ok()?.to_string();
    while !text.len().is_multiple_of(4) {
        text.push('=');
    }
    Some((decoded, crate::binary::decode(&text)?))
}

fn parse_time(value: &[u8]) -> Option<Timestamp> {
    let text = std::str::from_utf8(value).ok()?;
    let (negative, text) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    if whole.is_empty() || !whole.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if !fraction.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let seconds: i64 = whole.parse().ok()?;
    let digits: String = fraction
        .chars()
        .chain(std::iter::repeat('0'))
        .take(9)
        .collect();
    let nanos: u32 = digits.parse().ok()?;
    Some(match (negative, nanos) {
        (false, _) => Timestamp { seconds, nanos },
        (true, 0) => Timestamp {
            seconds: -seconds,
            nanos: 0,
        },
        (true, _) => Timestamp {
            seconds: -seconds - 1,
            nanos: 1_000_000_000 - nanos,
        },
    })
}

#[cfg(test)]
mod tests;
