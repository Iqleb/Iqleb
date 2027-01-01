use std::cell::{Cell, RefCell};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use zip::result::ZipResult;
use zip::ZipArchive;

use crate::claim::StagedTemp;
use crate::format::Sheet;
use crate::read::dimensions::{PartFault, RelatedParts, SheetParts};
use crate::read::excel::shared_strings::SharedStrings;
use crate::read::excel::styles::Classification;
use crate::read::excel::Loaded;
use crate::{Detail, IqlebError};

const LOCAL_HEADER_LEN: usize = 30;
const CENTRAL_HEADER_LEN: usize = 46;
const CENTRAL_HEADER_SIGNATURE: [u8; 4] = *b"PK\x01\x02";

pub(crate) type Archive = ZipArchive<SharedFile>;
pub(crate) type Staged = Option<Arc<StagedTemp>>;

#[derive(Clone)]
pub(crate) struct SharedFile {
    file: Arc<File>,
    position: u64,
    len: u64,
}

#[cfg(test)]
thread_local! {
    pub(crate) static READS_LEFT: Cell<i64> = const { Cell::new(i64::MAX) };
}

#[cfg(unix)]
pub(crate) fn read_at(file: &File, buf: &mut [u8], position: u64) -> io::Result<usize> {
    std::os::unix::fs::FileExt::read_at(file, buf, position)
}

#[cfg(windows)]
pub(crate) fn read_at(file: &File, buf: &mut [u8], position: u64) -> io::Result<usize> {
    std::os::windows::fs::FileExt::seek_read(file, buf, position)
}

thread_local! {
    static FAILED_READ: Cell<Option<i32>> = const { Cell::new(None) };
}

fn note_failure(error: &io::Error) {
    if error.kind() != io::ErrorKind::Interrupted {
        FAILED_READ.set(error.raw_os_error());
    }
}

pub(crate) fn reporting_failed_reads<T>(
    path: &Path,
    body: impl FnOnce() -> Result<T, IqlebError>,
) -> Result<T, IqlebError> {
    FAILED_READ.set(None);
    let found = body();
    match FAILED_READ.take() {
        Some(code) => Err(IqlebError::read(path, io::Error::from_raw_os_error(code))),
        None => found,
    }
}

impl Read for SharedFile {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        #[cfg(test)]
        if READS_LEFT.replace(READS_LEFT.get() - 1) == 0 {
            return Err(io::Error::from_raw_os_error(5)).inspect_err(note_failure);
        }
        let read = read_at(&self.file, buf, self.position).inspect_err(|error| {
            if self.position < self.len {
                note_failure(error);
            }
        })?;
        self.position += read as u64;
        Ok(read)
    }
}

impl Seek for SharedFile {
    fn seek(&mut self, target: SeekFrom) -> io::Result<u64> {
        let (base, delta) = match target {
            SeekFrom::Start(offset) => (0, i128::from(offset)),
            SeekFrom::Current(delta) => (self.position, i128::from(delta)),
            SeekFrom::End(delta) => (self.len, i128::from(delta)),
        };
        self.position = u64::try_from(i128::from(base) + delta).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "seek before the start of the file",
            )
        })?;
        Ok(self.position)
    }
}

#[derive(Default)]
pub(crate) struct Memo {
    pub(crate) sheets: OnceLock<Arc<Vec<Sheet>>>,
    pub(crate) parts: OnceLock<SheetParts>,
    pub(crate) flags: OnceLock<(bool, bool)>,
    pub(crate) checked: OnceLock<()>,
    pub(crate) kind: OnceLock<Option<crate::read::excel::Kind>>,
    pub(crate) related: OnceLock<Result<RelatedParts, PartFault>>,
    pub(crate) strings: OnceLock<Result<Arc<SharedStrings>, (bool, Detail)>>,
    pub(crate) styles: OnceLock<Result<Arc<Vec<Classification>>, Detail>>,
    pub(crate) staged: Mutex<Option<Staged>>,
    pub(crate) resolved_text: std::sync::atomic::AtomicU64,
}

static SHARED: Mutex<Vec<(PathBuf, Archive, Arc<Memo>)>> = Mutex::new(Vec::new());

#[cfg(debug_assertions)]
static PARSES: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

#[cfg(debug_assertions)]
#[doc(hidden)]
pub fn archive_parses(path: &Path) -> usize {
    PARSES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .filter(|parsed| *parsed == path)
        .count()
}

fn parse(path: &Path) -> ZipResult<Archive> {
    let file = File::open(path).inspect_err(note_failure)?;
    let len = file.metadata().inspect_err(note_failure)?.len();
    let mut head = [0u8; 4];
    let read = read_at(&file, &mut head, 0).inspect_err(note_failure)?;
    if read == head.len() && head == crate::read::excel::OLE_MAGIC {
        return Err(zip::result::ZipError::InvalidArchive(
            "not a ZIP package".into(),
        ));
    }
    #[cfg(debug_assertions)]
    PARSES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(path.to_path_buf());
    ZipArchive::new(SharedFile {
        file: Arc::new(file),
        position: 0,
        len,
    })
}

pub(crate) fn open(path: &Path) -> ZipResult<Archive> {
    let shared = SHARED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|(shared, ..)| shared == path)
        .map(|(_, archive, _)| archive.clone());
    shared.map_or_else(|| parse(path), Ok)
}

fn central_records(file: &mut SharedFile, start: u64) -> io::Result<usize> {
    let mut records = 0;
    let mut position = start;
    let mut header = [0u8; CENTRAL_HEADER_LEN];
    loop {
        file.seek(SeekFrom::Start(position))?;
        match file.read_exact(&mut header) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(records),
            Err(error) => return Err(error),
        }
        if header[..4] != CENTRAL_HEADER_SIGNATURE {
            return Ok(records);
        }
        records += 1;
        let variable: u64 = [28, 30, 32]
            .into_iter()
            .map(|at| u64::from(u16::from_le_bytes([header[at], header[at + 1]])))
            .sum();
        position += CENTRAL_HEADER_LEN as u64 + variable;
    }
}

pub(crate) fn local_names_agree(archive: &mut Archive) -> io::Result<bool> {
    let mut file = archive.clone().into_inner();
    if central_records(&mut file, archive.central_directory_start())? != archive.len() {
        return Ok(false);
    }
    for index in 0..archive.len() {
        let (start, central) = match archive.by_index_raw(index) {
            Ok(entry) => (entry.header_start(), entry.name_raw().to_vec()),
            Err(zip::result::ZipError::Io(error)) => return Err(error),
            Err(_) => return Ok(false),
        };
        let mut header = [0u8; LOCAL_HEADER_LEN];
        file.seek(SeekFrom::Start(start))?;
        file.read_exact(&mut header)?;
        if usize::from(u16::from_le_bytes([header[26], header[27]])) != central.len() {
            return Ok(false);
        }
        let mut local = io::BufReader::new((&mut file).take(central.len() as u64));
        for expected in &central {
            let mut byte = [0u8; 1];
            if local.read(&mut byte)? != 1 || byte[0] != *expected {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

pub(crate) fn open_archive(path: &Path) -> Result<Archive, IqlebError> {
    open(path).map_err(|error| match File::open(path) {
        Err(io) => IqlebError::io(path, io),
        Ok(_) => IqlebError::read(path, error),
    })
}

pub(crate) fn share_staged(path: &Path) {
    if let Ok(archive) = parse(path) {
        SHARED.lock().unwrap_or_else(PoisonError::into_inner).push((
            path.to_path_buf(),
            archive,
            Arc::default(),
        ));
    }
}

pub(crate) fn memo(path: &Path) -> Option<Arc<Memo>> {
    SHARED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|(shared, ..)| shared == path)
        .map(|(.., memo)| Arc::clone(memo))
}

struct Book {
    path: PathBuf,
    owner: u64,
    loads: usize,
    kept: Option<Arc<Loaded>>,
}

static BOOKS: Mutex<Vec<Book>> = Mutex::new(Vec::new());
const MAX_FINISHED: usize = 1024;

static FINISHED: Mutex<Vec<(PathBuf, usize)>> = Mutex::new(Vec::new());
static OWNERS: AtomicU64 = AtomicU64::new(0);

pub(crate) fn workbook(
    path: &Path,
    load: impl FnOnce() -> Result<Loaded, IqlebError>,
) -> Result<(Arc<Loaded>, bool), IqlebError> {
    let mut books = BOOKS.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(index) = books.iter().position(|book| book.path == path) else {
        return Ok((Arc::new(load()?), false));
    };
    if let Some(loaded) = &books[index].kept {
        return Ok((Arc::clone(loaded), true));
    }
    let owner = books[index].owner;
    books
        .iter_mut()
        .filter(|book| book.owner == owner)
        .for_each(|book| book.kept = None);
    books[index].loads += 1;
    let loaded = Arc::new(load()?);
    books[index].kept = Some(Arc::clone(&loaded));
    Ok((loaded, true))
}

#[doc(hidden)]
pub fn workbook_loads(path: &Path) -> Option<usize> {
    let loads = BOOKS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|book| book.path == path)
        .map(|book| book.loads);
    loads.or_else(|| {
        FINISHED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|(finished, _)| finished == path)
            .map(|(_, loads)| *loads)
    })
}

const MAX_SHARED_INPUTS: usize = 64;
const DESCRIPTOR_MARGIN: u64 = 16;
const DESCRIPTORS_PER_SHARED_INPUT: u64 = 2;

thread_local! {
    static SHARED_INPUT_CAP: Cell<usize> = const { Cell::new(MAX_SHARED_INPUTS) };
}

pub fn shared_input_cap(limit: Option<u64>, jobs: usize) -> usize {
    limit.map_or(MAX_SHARED_INPUTS, |limit| {
        let spare =
            limit.saturating_sub(jobs as u64 + DESCRIPTOR_MARGIN) / DESCRIPTORS_PER_SHARED_INPUT;
        usize::try_from(spare).map_or(MAX_SHARED_INPUTS, |spare| spare.min(MAX_SHARED_INPUTS))
    })
}

fn soft_open_file_limit() -> Option<u64> {
    std::fs::read_to_string("/proc/self/limits")
        .ok()?
        .lines()
        .find_map(|line| line.strip_prefix("Max open files"))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

pub fn bound_sharing_by_open_files(jobs: usize) -> usize {
    let cap = shared_input_cap(soft_open_file_limit(), jobs);
    SHARED_INPUT_CAP.set(cap);
    cap
}

thread_local! {
    static ADOPTED: RefCell<Option<Vec<PathBuf>>> = const { RefCell::new(None) };
}

pub struct SharedArchives(Vec<PathBuf>, u64);

pub fn share_archives(paths: &[PathBuf]) -> SharedArchives {
    ADOPTED.with(|adopted| {
        adopted.borrow_mut().get_or_insert_with(Vec::new);
    });
    let mut shared = SharedArchives(Vec::new(), OWNERS.fetch_add(1, Ordering::Relaxed));
    shared.share(paths);
    shared
}

fn adopted_count() -> usize {
    ADOPTED.with(|adopted| adopted.borrow().as_ref().map_or(0, Vec::len))
}

pub(crate) fn adopt(path: &Path, staged: &Arc<StagedTemp>) {
    let armed = ADOPTED.with(|adopted| adopted.borrow().is_some());
    if !armed || adopted_count() >= SHARED_INPUT_CAP.get() {
        return;
    }
    let Ok(archive) = parse(path) else {
        return;
    };
    let mut shared = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
    if shared.iter().any(|(taken, ..)| taken == path) {
        return;
    }
    let memo = Memo {
        staged: Mutex::new(Some(Some(Arc::clone(staged)))),
        ..Memo::default()
    };
    shared.push((path.to_path_buf(), archive, Arc::new(memo)));
    drop(shared);
    share_staged(staged.path());
    ADOPTED.with(|adopted| {
        adopted
            .borrow_mut()
            .get_or_insert_with(Vec::new)
            .push(path.to_path_buf());
    });
}

impl SharedArchives {
    pub fn share_workbooks(&mut self, paths: &[PathBuf]) {
        self.share(paths);
        let mut books = BOOKS.lock().unwrap_or_else(PoisonError::into_inner);
        for path in paths {
            if books.iter().all(|book| book.path != *path) {
                books.push(Book {
                    path: path.clone(),
                    owner: self.1,
                    loads: 0,
                    kept: None,
                });
            }
        }
    }

    pub fn share(&mut self, paths: &[PathBuf]) {
        for path in paths {
            if self.0.len() + adopted_count() >= SHARED_INPUT_CAP.get() {
                break;
            }
            if let Ok(archive) = parse(path) {
                let mut shared = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
                if shared.iter().all(|(taken, ..)| taken != path) {
                    shared.push((path.clone(), archive, Arc::default()));
                    self.0.push(path.clone());
                }
            }
        }
    }
}

impl Drop for SharedArchives {
    fn drop(&mut self) {
        let owner = self.1;
        let mut books = BOOKS.lock().unwrap_or_else(PoisonError::into_inner);
        let mut finished = FINISHED.lock().unwrap_or_else(PoisonError::into_inner);
        for book in books.iter().filter(|book| book.owner == owner) {
            finished.retain(|(path, _)| *path != book.path);
            finished.push((book.path.clone(), book.loads));
        }
        let excess = finished.len().saturating_sub(MAX_FINISHED);
        finished.drain(..excess);
        drop(finished);
        books.retain(|book| book.owner != owner);
        drop(books);
        let adopted = ADOPTED.with(|adopted| adopted.borrow_mut().take().unwrap_or_default());
        let owned: Vec<PathBuf> = self.0.iter().chain(&adopted).cloned().collect();
        let memos: Vec<Arc<Memo>> = SHARED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|(path, ..)| owned.contains(path))
            .map(|(.., memo)| Arc::clone(memo))
            .collect();
        let staged: Vec<PathBuf> = memos
            .iter()
            .filter_map(|memo| {
                let slot = memo.staged.lock().unwrap_or_else(PoisonError::into_inner);
                slot.as_ref()?
                    .as_ref()
                    .map(|file| file.path().to_path_buf())
            })
            .collect();
        SHARED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|(path, ..)| !owned.contains(path) && !staged.contains(path));
    }
}

#[cfg(test)]
mod cap_tests;

#[cfg(test)]
mod local_names_tests;

#[cfg(test)]
mod tests;
