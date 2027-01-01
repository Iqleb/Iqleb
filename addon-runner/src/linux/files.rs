use std::ffi::CString;
use std::fs::File;
use std::io::{Error, ErrorKind, Read, Result, Seek, SeekFrom};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

const EXECUTE: u64 = 1;
const WRITE: u64 = 1 << 1;
const READ: u64 = 1 << 2;
const LIST: u64 = 1 << 3;
const CREATE_FILE: u64 = 1 << 8;
const TRUNCATE: u64 = 1 << 14;
const HANDLED: u64 = (1 << 15) - 1;
const VERSION: u32 = 1;
const BENEATH: u32 = 1;
const LIBRARIES: [&str; 4] = ["/lib", "/lib64", "/usr/lib", "/usr/lib64"];
const LIBRARY_LIST: &str = "/etc/ld.so.cache";
const LONGEST_LOADER: u64 = 4096;

#[repr(C)]
struct Handled {
    files: u64,
}

#[repr(C, packed)]
struct Beneath {
    allowed: u64,
    parent: i32,
}

pub(super) struct Reach<'a> {
    pub(super) executable: &'a Path,
    pub(super) files: &'a [PathBuf],
    pub(super) staging: &'a Path,
    pub(super) decoy: &'a Path,
    pub(super) loader: Option<&'a Path>,
    pub(super) input: Option<&'a Path>,
}

fn checked(result: libc::c_long) -> Result<libc::c_long> {
    if result < 0 {
        Err(Error::last_os_error())
    } else {
        Ok(result)
    }
}

pub(super) fn landlock_version() -> i64 {
    let none = std::ptr::null::<Handled>();
    unsafe { libc::syscall(libc::SYS_landlock_create_ruleset, none, 0usize, VERSION) }
}

impl Reach<'_> {
    pub(super) fn rules(&self) -> Result<OwnedFd> {
        let handled = Handled { files: HANDLED };
        let size = size_of::<Handled>();
        let rules = checked(unsafe {
            libc::syscall(libc::SYS_landlock_create_ruleset, &handled, size, 0u32)
        })?;
        let rules = unsafe { OwnedFd::from_raw_fd(rules as i32) };
        allow(&rules, self.executable, EXECUTE | READ)?;
        for file in self.files {
            allow(&rules, file, READ)?;
        }
        allow(
            &rules,
            self.staging,
            READ | LIST | WRITE | CREATE_FILE | TRUNCATE,
        )?;
        allow(&rules, self.decoy, READ)?;
        if let Some(input) = self.input {
            allow(&rules, input, READ)?;
        }
        if let Some(loader) = self.loader {
            allow(&rules, loader, EXECUTE | READ)?;
            for folder in library_folders() {
                allow(&rules, &folder, READ | LIST)?;
            }
            if Path::new(LIBRARY_LIST).exists() {
                allow(&rules, Path::new(LIBRARY_LIST), READ)?;
            }
        }
        Ok(rules)
    }
}

fn allow(rules: &OwnedFd, path: &Path, allowed: u64) -> Result<()> {
    let path = CString::new(path.as_os_str().as_bytes())?;
    let flags = libc::O_PATH | libc::O_CLOEXEC;
    let opened = checked(unsafe { libc::open(path.as_ptr(), flags) }.into())?;
    let opened = unsafe { OwnedFd::from_raw_fd(opened as i32) };
    let rule = Beneath {
        allowed,
        parent: opened.as_raw_fd(),
    };
    let rules = rules.as_raw_fd();
    checked(unsafe { libc::syscall(libc::SYS_landlock_add_rule, rules, BENEATH, &rule, 0u32) })?;
    Ok(())
}

fn library_folders() -> Vec<PathBuf> {
    LIBRARIES
        .iter()
        .filter_map(|folder| std::fs::canonicalize(folder).ok())
        .collect()
}

pub(super) fn loader(executable: &Path) -> Result<Option<PathBuf>> {
    let Some(named) = named_loader(executable)? else {
        return Ok(None);
    };
    let loader = std::fs::canonicalize(named)?;
    let known = library_folders()
        .iter()
        .any(|folder| loader.starts_with(folder));
    known.then_some(Some(loader)).ok_or_else(|| {
        Error::new(
            ErrorKind::InvalidData,
            "it needs a loader outside the system libraries",
        )
    })
}

fn named_loader(executable: &Path) -> Result<Option<PathBuf>> {
    let mut file = File::open(executable)?;
    let mut header = [0; 64];
    file.read_exact(&mut header)?;
    if header[..6] != *b"\x7fELF\x02\x01" || header[18..20] != [62, 0] {
        return Err(Error::new(
            ErrorKind::InvalidData,
            "it is not a program for 64-bit x86 Linux",
        ));
    }
    let count = u16::from_le_bytes([header[56], header[57]]);
    file.seek(SeekFrom::Start(number(&header[32..])))?;
    for _ in 0..count {
        let mut part = [0; 56];
        file.read_exact(&mut part)?;
        if part[..4] == [3, 0, 0, 0] {
            file.seek(SeekFrom::Start(number(&part[8..])))?;
            let mut name = Vec::new();
            file.take(number(&part[32..]).min(LONGEST_LOADER))
                .read_to_end(&mut name)?;
            name.truncate(
                name.iter()
                    .position(|byte| *byte == 0)
                    .unwrap_or(name.len()),
            );
            return Ok(Some(std::ffi::OsStr::from_bytes(&name).into()));
        }
    }
    Ok(None)
}

fn number(bytes: &[u8]) -> u64 {
    bytes[..8]
        .iter()
        .rev()
        .fold(0, |number, byte| number << 8 | u64::from(*byte))
}
