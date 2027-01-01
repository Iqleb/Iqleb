use rusqlite::{Connection, OpenFlags};
use std::path::Path;
#[cfg(test)]
use std::path::PathBuf;
#[cfg(test)]
use std::sync::{Mutex, PoisonError};

use super::errors::read_error;
use crate::{Detail, IqlebError, Ours};

const MAGIC: &[u8; 16] = b"SQLite format 3\0";

const HEADER_LEN: usize = 100;

pub(super) fn check_header(path: &Path) -> Result<(), IqlebError> {
    use std::io::Read;

    let mut file = std::fs::File::open(path).map_err(|e| IqlebError::io(path, e))?;
    let mut head = [0u8; HEADER_LEN];
    let mut filled = 0;
    while filled < head.len() {
        let n = file
            .read(&mut head[filled..])
            .map_err(|e| IqlebError::io(path, e))?;
        if n == 0 {
            break;
        }
        filled += n;
    }
    if filled == 0 {
        return Err(IqlebError::EmptyInput {
            path: path.display().to_string(),
            detail: Detail::None,
        });
    }
    if filled < MAGIC.len() || &head[..MAGIC.len()] != MAGIC {
        return Err(IqlebError::InvalidData {
            path: path.display().to_string(),
            expected: Detail::ours(Ours::SqliteDatabase),
            detail: Detail::ours(Ours::SqliteHeaderMissing),
        });
    }
    let length = file.metadata().map_err(|e| IqlebError::io(path, e))?.len();
    if filled < HEADER_LEN
        || length < declared_size(&head).unwrap_or(0) && !sidecar_present(path, "-wal", true)
    {
        return Err(IqlebError::InvalidData {
            path: path.display().to_string(),
            expected: Detail::ours(Ours::SqliteDatabase),
            detail: Detail::ours(Ours::SqliteFileEndsBeforeHeaderSize),
        });
    }
    Ok(())
}

pub(super) fn declared_size(head: &[u8; HEADER_LEN]) -> Option<u64> {
    let be32 = |at: usize| u32::from_be_bytes(head[at..at + 4].try_into().unwrap());
    let page_size = match u16::from_be_bytes([head[16], head[17]]) {
        1 => 65536,
        size @ 512..=32768 if size.is_power_of_two() => u64::from(size),
        _ => return None,
    };
    let pages = be32(28);
    (be32(24) == be32(92)).then(|| u64::from(pages) * page_size)
}

#[cfg(test)]
pub(super) static OPENS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

pub(super) fn connect(path: &Path) -> Result<Connection, IqlebError> {
    #[cfg(test)]
    OPENS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(path.to_path_buf());
    check_header(path)?;
    #[cfg(windows)]
    let connection_path = std::fs::canonicalize(path).map_err(|e| IqlebError::read(path, e))?;
    #[cfg(not(windows))]
    let connection_path = Path::new(".").join(path);
    #[cfg(windows)]
    if connection_path.to_str().is_none() {
        return Err(IqlebError::ReadFailed {
            path: path.display().to_string(),
            detail: Detail::ours(Ours::SqlitePathNotUnicode),
        });
    }
    let error = match open_probed(connection_path, READ_ONLY) {
        Ok(conn) => return confirm_identity(conn, path),
        Err(error) => error,
    };
    if is_cannot_open(&error) || is_read_only_folder(&error) {
        if let Some(conn) = open_immutable(path) {
            return confirm_identity(conn, path);
        }
    }
    Err(read_error(path, error))
}

#[cfg(windows)]
pub(super) fn confirm_identity(conn: Connection, path: &Path) -> Result<Connection, IqlebError> {
    let opened = conn
        .path()
        .and_then(|opened| std::fs::canonicalize(opened).ok());
    if opened.is_some() && opened == std::fs::canonicalize(path).ok() {
        return Ok(conn);
    }
    Err(IqlebError::ReadFailed {
        path: path.display().to_string(),
        detail: Detail::ours(Ours::SqlitePathAliased),
    })
}

#[cfg(not(windows))]
pub(super) fn confirm_identity(conn: Connection, _path: &Path) -> Result<Connection, IqlebError> {
    Ok(conn)
}

pub(super) const READ_ONLY: OpenFlags =
    OpenFlags::SQLITE_OPEN_READ_ONLY.union(OpenFlags::SQLITE_OPEN_NO_MUTEX);

pub(super) fn open_probed(
    target: impl AsRef<Path>,
    flags: OpenFlags,
) -> rusqlite::Result<Connection> {
    let conn = Connection::open_with_flags(target, flags)?;
    conn.query_row("PRAGMA schema_version", [], |row| row.get::<_, i64>(0))?;
    Ok(conn)
}

pub(super) fn is_cannot_open(error: &rusqlite::Error) -> bool {
    matches!(
        error,
        rusqlite::Error::SqliteFailure(failure, _)
            if failure.code == rusqlite::ErrorCode::CannotOpen
    )
}

pub(super) fn is_read_only_folder(error: &rusqlite::Error) -> bool {
    matches!(
        error,
        rusqlite::Error::SqliteFailure(failure, _)
            if failure.extended_code.get() == rusqlite::ffi::SQLITE_READONLY_DIRECTORY
                || failure.extended_code.get() == rusqlite::ffi::SQLITE_READONLY_CANTINIT
    )
}

pub(super) fn sidecar_present(database: &Path, suffix: &str, empty_is_absent: bool) -> bool {
    let mut name = database.as_os_str().to_owned();
    name.push(suffix);
    match std::fs::metadata(name) {
        Ok(meta) => !(empty_is_absent && meta.len() == 0),
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
    }
}

pub(super) fn open_immutable(path: &Path) -> Option<Connection> {
    let real = std::fs::canonicalize(path).ok()?;
    if sidecar_present(&real, "-wal", true) || sidecar_present(&real, "-journal", false) {
        return None;
    }
    let real = real.to_str()?;
    #[cfg(windows)]
    let uri_path = windows_uri_path(real);
    #[cfg(not(windows))]
    let uri_path = real.to_string();
    open_probed(
        immutable_uri(&uri_path),
        READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
    )
    .ok()
}

#[cfg(any(windows, test))]
pub(super) fn windows_uri_path(path: &str) -> String {
    if path.starts_with(r"\\?\") && !path.starts_with(r"\\?\UNC\") {
        return format!("/{path}");
    }
    let path = match path.strip_prefix(r"\\?\UNC\") {
        Some(rest) => format!(r"\\{rest}"),
        None => path.to_string(),
    };
    let path = path.replace('\\', "/");
    if path.as_bytes().get(1) == Some(&b':') {
        format!("/{path}")
    } else {
        path
    }
}

pub(super) fn immutable_uri(path: &str) -> String {
    use std::fmt::Write;

    let mut uri = String::from("file://");
    for byte in path.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                uri.push(char::from(byte))
            }
            _ => write!(uri, "%{byte:02X}").expect("writing to a String cannot fail"),
        }
    }
    uri.push_str("?mode=ro&immutable=1");
    uri
}

pub(super) fn is_wal(path: &Path) -> bool {
    use std::io::Read;

    let mut head = [0u8; 20];
    std::fs::File::open(path)
        .and_then(|mut file| file.read_exact(&mut head))
        .is_ok()
        && head[18] == 2
        && head[19] == 2
}
