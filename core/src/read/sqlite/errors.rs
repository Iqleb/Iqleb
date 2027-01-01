use rusqlite::{Connection, ErrorCode};
use std::path::Path;

use super::connection::{is_cannot_open, is_read_only_folder, is_wal};
use super::tables::columns;
use super::tables::quote_ident;
use crate::cancel::{self, ConversionCancellation};
use crate::convert::admission::{exceeds_limit, too_large, MAX_BATCH_BYTES};
use crate::read::DISCOVERY_TICK;
use crate::{Detail, IqlebError, Ours};

pub(super) fn batch_limit() -> usize {
    #[cfg(debug_assertions)]
    if let Some(limit) = std::env::var("IQLEB_SQLITE_TEST_BATCH_LIMIT")
        .ok()
        .and_then(|limit| limit.parse().ok())
    {
        return limit;
    }
    MAX_BATCH_BYTES
}

pub(super) fn is_too_big(error: &rusqlite::Error) -> bool {
    matches!(error, rusqlite::Error::SqliteFailure(failure, _) if failure.code == ErrorCode::TooBig)
}

pub(super) fn oversized_cell(path: &Path, table: &str, column: &str, bytes: usize) -> IqlebError {
    too_large(
        path,
        &format!("SQLite column '{column}' of table '{table}'"),
        bytes,
        batch_limit(),
    )
}

#[cfg(test)]
thread_local! {
    pub(super) static REFUSAL_PROBES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(super) fn oversized_column(
    conn: &Connection,
    table: &str,
    path: &Path,
    cancellation: &ConversionCancellation,
    row: Option<u64>,
) -> Result<Option<String>, IqlebError> {
    let Ok(names) = columns(conn, table) else {
        return Ok(None);
    };
    let window = row.map_or(String::new(), |row| format!(" LIMIT 1 OFFSET {row}"));
    let refuses = |range: &[String]| -> Result<bool, IqlebError> {
        #[cfg(test)]
        REFUSAL_PROBES.with(|probes| probes.set(probes.get() + 1));
        let nulls: Vec<String> = range
            .iter()
            .map(|column| format!("{} IS NULL", quote_ident(column)))
            .collect();
        let sql = format!(
            "SELECT {} FROM {} NOT INDEXED{window}",
            nulls.join(", "),
            quote_ident(table)
        );
        let Ok(mut stmt) = conn.prepare(&sql) else {
            return Ok(false);
        };
        let Ok(mut rows) = stmt.query([]) else {
            return Ok(false);
        };
        let mut seen = 0usize;
        loop {
            if seen.is_multiple_of(DISCOVERY_TICK) {
                cancellation.checkpoint(path, cancel::SQLITE_STEP)?;
            }
            seen += 1;
            match rows.next() {
                Ok(Some(_)) => {}
                Ok(None) => return Ok(false),
                Err(error) => return Ok(is_too_big(&error)),
            }
        }
    };
    if !refuses(&names)? {
        return Ok(None);
    }
    let (mut low, mut high) = (0, names.len());
    while high - low > 1 {
        let middle = low + (high - low) / 2;
        if refuses(&names[low..middle])? {
            high = middle;
        } else {
            low = middle;
        }
    }
    Ok(Some(names[low].clone()))
}

pub(super) fn is_interrupted(error: &rusqlite::Error) -> bool {
    matches!(error, rusqlite::Error::SqliteFailure(failure, _) if failure.code == ErrorCode::OperationInterrupted)
}

pub(super) fn value_error(
    conn: &Connection,
    table: &str,
    path: &Path,
    cancellation: &ConversionCancellation,
    row: Option<u64>,
    error: rusqlite::Error,
) -> IqlebError {
    if is_interrupted(&error) && cancellation.is_cancelled() {
        return cancel::cancelled(path, cancel::PLANNING);
    }
    if !is_too_big(&error) {
        return table_error(conn, path, table, error);
    }
    match oversized_column(conn, table, path, cancellation, row) {
        Ok(Some(column)) => exceeds_limit(
            path,
            &format!("SQLite column '{column}' of table '{table}'"),
            batch_limit(),
        ),
        Ok(None) => table_error(conn, path, table, error),
        Err(cancelled) => cancelled,
    }
}

pub(super) fn environment_error(path: &Path, error: &rusqlite::Error) -> Option<IqlebError> {
    match error {
        rusqlite::Error::SqliteFailure(failure, _)
            if failure.extended_code.get() == rusqlite::ffi::SQLITE_READONLY_ROLLBACK =>
        {
            Some(IqlebError::ReadFailed {
                path: path.display().to_string(),
                detail: Detail::ours(Ours::SqliteHotJournal),
            })
        }
        rusqlite::Error::SqliteFailure(failure, _)
            if (failure.code == rusqlite::ErrorCode::CannotOpen || is_read_only_folder(error))
                && is_wal(path) =>
        {
            Some(IqlebError::ReadFailed {
                path: path.display().to_string(),
                detail: Detail::ours(Ours::SqliteWalNeedsWritableFolder),
            })
        }
        _ => None,
    }
}

pub(super) fn damaged_error(path: &Path, error: &rusqlite::Error) -> Option<IqlebError> {
    let damaged = match error {
        rusqlite::Error::SqliteFailure(failure, message) => {
            matches!(
                failure.code,
                ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase
            ) || message.as_deref() == Some("unsupported file format")
        }
        rusqlite::Error::Utf8Error(..) => true,
        _ => false,
    };
    damaged.then(|| damaged_schema(path))
}

pub(super) fn damaged_schema(path: &Path) -> IqlebError {
    IqlebError::InvalidData {
        path: path.display().to_string(),
        expected: Detail::ours(Ours::SqliteDatabase),
        detail: Detail::ours(Ours::SqliteDatabaseDamaged),
    }
}

pub(super) fn descriptor_error(path: &Path, error: &rusqlite::Error) -> Option<IqlebError> {
    if !is_cannot_open(error) {
        return None;
    }
    std::fs::File::open(path)
        .err()
        .and_then(|source| descriptor_io(path, source))
}

pub(super) fn descriptor_io(path: &Path, source: std::io::Error) -> Option<IqlebError> {
    crate::error::is_out_of_descriptors(&source).then(|| IqlebError::io(path, source))
}

pub(crate) fn read_error(path: &Path, error: rusqlite::Error) -> IqlebError {
    descriptor_error(path, &error)
        .or_else(|| environment_error(path, &error))
        .or_else(|| damaged_error(path, &error))
        .unwrap_or_else(|| IqlebError::read(path, error))
}

pub(super) fn is_contentless_fts4(conn: &Connection, table: &str) -> bool {
    conn.query_row(
        "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = ?",
        [table],
        |row| row.get::<_, String>(0),
    )
    .is_ok_and(|sql| {
        let sql: String = sql
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .to_ascii_lowercase();
        sql.contains("fts4(") && (sql.contains("content=\"\"") || sql.contains("content=''"))
    })
}

pub(super) fn table_error(
    conn: &Connection,
    path: &Path,
    table: &str,
    error: rusqlite::Error,
) -> IqlebError {
    if let Some(environment) = environment_error(path, &error) {
        return environment;
    }
    if let Some(damaged) = damaged_error(path, &error) {
        return damaged;
    }
    let reason = if is_contentless_fts4(conn, table) {
        format!("its content is not stored (contentless FTS4 table): {error}")
    } else {
        error.to_string()
    };
    IqlebError::ReadFailed {
        path: path.display().to_string(),
        detail: Detail::foreign(format!("table '{table}' can't be read: {reason}")),
    }
}
