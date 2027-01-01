use rusqlite::types::ValueRef;
use rusqlite::Connection;
use std::ffi::c_int;
use std::path::Path;

use super::errors::{read_error, table_error, value_error};
use super::tables::quote_ident;
use crate::cancel::{self, ConversionCancellation};
use crate::read::DISCOVERY_TICK;
use crate::types::{ColKind, MAX_EXACT_FLOAT_INTEGER};
use crate::IqlebError;

const MAX_PREALLOCATED_COLUMNS: usize = 16 * 1024;

pub(super) const PROBE_CHUNK: usize = 400;

pub(super) const PROGRESS_INTERVAL: c_int = 10_000;

pub(super) struct InterruptGuard<'a>(&'a mut Connection);

impl<'a> InterruptGuard<'a> {
    pub(super) fn install(
        conn: &'a mut Connection,
        interrupted: impl FnMut() -> bool + Send + 'static,
    ) -> rusqlite::Result<Self> {
        conn.progress_handler(PROGRESS_INTERVAL, Some(interrupted))?;
        Ok(Self(conn))
    }

    pub(super) fn on_cancel(
        conn: &'a mut Connection,
        path: &Path,
        cancellation: &ConversionCancellation,
    ) -> Result<Self, IqlebError> {
        let token = cancellation.clone();
        Self::install(conn, move || token.is_cancelled()).map_err(|e| read_error(path, e))
    }
}

impl std::ops::Deref for InterruptGuard<'_> {
    type Target = Connection;

    fn deref(&self) -> &Connection {
        self.0
    }
}

impl Drop for InterruptGuard<'_> {
    fn drop(&mut self) {
        let _ = self.0.progress_handler(0, None::<fn() -> bool>);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ClassMask(pub(super) i64);

impl ClassMask {
    pub(super) const INTEGER: i64 = 1;
    pub(super) const REAL: i64 = 2;
    pub(super) const TEXT: i64 = 4;
    pub(super) const BLOB: i64 = 8;
    pub(super) const WIDE_INTEGER: i64 = 16;

    pub(super) fn kind(self) -> ColKind {
        let mut kind = ColKind::Unknown;
        for (bit, class) in [
            (Self::INTEGER, self.integer_kind()),
            (Self::REAL, ColKind::Float),
            (Self::TEXT, ColKind::Str),
            (Self::BLOB, ColKind::Binary),
        ] {
            if self.0 & bit != 0 {
                kind = kind.merge(class);
            }
        }
        kind
    }

    fn integer_kind(self) -> ColKind {
        if self.0 & Self::WIDE_INTEGER != 0 {
            ColKind::WideInteger
        } else {
            ColKind::Integer
        }
    }

    pub(super) fn declared(declared_type: &str) -> ClassMask {
        let upper = declared_type.to_ascii_uppercase();
        let has = |needles: &[&str]| needles.iter().any(|n| upper.contains(n));
        ClassMask(if has(&["INT"]) {
            Self::INTEGER
        } else if has(&["CHAR", "CLOB", "TEXT"]) {
            Self::TEXT
        } else if has(&["BLOB"]) {
            Self::BLOB
        } else if upper.trim().is_empty() {
            0
        } else {
            Self::REAL
        })
    }

    pub(super) fn blob_is_mixed(self) -> bool {
        self.0 & Self::BLOB != 0 && self.0 & !Self::BLOB != 0
    }
}

pub(super) fn probe_expression(column: &str) -> String {
    let c = quote_ident(column);
    let m = MAX_EXACT_FLOAT_INTEGER;
    format!(
        "coalesce(max(CASE WHEN typeof({c}) = 'integer' THEN CASE WHEN {c} COLLATE BINARY > {m} \
         OR {c} COLLATE BINARY < -{m} THEN {} ELSE {} END ELSE 0 END), 0) \
         + coalesce(max(typeof({c}) = 'real'), 0) * {} \
         + coalesce(max(typeof({c}) = 'text'), 0) * {} \
         + coalesce(max(typeof({c}) = 'blob'), 0) * {}",
        ClassMask::INTEGER | ClassMask::WIDE_INTEGER,
        ClassMask::INTEGER,
        ClassMask::REAL,
        ClassMask::TEXT,
        ClassMask::BLOB,
    )
}

pub(super) fn select_all(table: &str, bound: Option<u64>) -> String {
    let sql = format!("SELECT * FROM {}", quote_ident(table));
    match bound {
        Some(rows) => format!("{sql} LIMIT {rows}"),
        None => sql,
    }
}

pub(super) fn has_rows_past(conn: &Connection, table: &str, rows: u64) -> rusqlite::Result<bool> {
    let sql = format!(
        "SELECT EXISTS(SELECT 1 FROM {} LIMIT 1 OFFSET {rows})",
        quote_ident(table)
    );
    conn.query_row(&sql, [], |row| row.get(0))
}

pub(super) fn column_masks(
    conn: &Connection,
    table: &str,
    columns: &[String],
    bound: Option<u64>,
) -> rusqlite::Result<(Vec<ClassMask>, u64)> {
    let source = match bound {
        Some(rows) => {
            let binary: Vec<String> = columns
                .iter()
                .map(|c| format!("{0} COLLATE BINARY AS {0}", quote_ident(c)))
                .collect();
            format!(
                "(SELECT {} FROM {} LIMIT {rows})",
                binary.join(", "),
                quote_ident(table)
            )
        }
        None => quote_ident(table),
    };
    let mut masks_out = Vec::with_capacity(columns.len().min(MAX_PREALLOCATED_COLUMNS));
    let mut rows: u64 = 0;

    for chunk in columns.chunks(PROBE_CHUNK) {
        let mut selects = vec!["count(*)".to_string()];
        selects.extend(chunk.iter().map(|c| probe_expression(c)));
        let sql = format!("SELECT {} FROM {source}", selects.join(", "));
        let mut stmt = conn.prepare(&sql)?;
        let masks = stmt.query_row([], |row| {
            rows = row.get::<_, i64>(0)?.max(0) as u64;
            (1..=chunk.len())
                .map(|i| row.get::<_, i64>(i).map(ClassMask))
                .collect::<rusqlite::Result<Vec<ClassMask>>>()
        })?;
        masks_out.extend(masks);
    }

    Ok((masks_out, rows))
}

/// Single-pass `ValueRef` discovery: one `SELECT *` scan derives every
/// column's `ClassMask` from the actual storage class of each value, the
/// same classes `probe_expression`'s SQL `typeof()` checks (a NULL
/// contributes no bit either way). Used above `PROBE_CHUNK` columns, where
/// `column_masks` would otherwise need more than one scan; below it,
/// `column_masks`'s single SQL aggregate query stays cheaper (one Rust/FFI
/// round trip instead of one per row) so this is not used unconditionally.
pub(super) fn stream_masks(
    conn: &Connection,
    table: &str,
    columns: &[String],
    bound: Option<u64>,
    path: &Path,
    cancellation: &ConversionCancellation,
) -> Result<(Vec<ClassMask>, u64), IqlebError> {
    let sql = select_all(table, bound);
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| table_error(conn, path, table, e))?;
    let mut rows = stmt
        .query([])
        .map_err(|e| table_error(conn, path, table, e))?;

    let mut masks = vec![0i64; columns.len()];
    let mut total_rows: u64 = 0;

    while let Some(row) = rows
        .next()
        .map_err(|e| value_error(conn, table, path, cancellation, Some(total_rows), e))?
    {
        if (total_rows as usize).is_multiple_of(DISCOVERY_TICK) {
            cancellation.checkpoint(path, cancel::SQLITE_STEP)?;
        }
        for (col, mask) in masks.iter_mut().enumerate() {
            let bit = match row
                .get_ref(col)
                .map_err(|e| value_error(conn, table, path, cancellation, Some(total_rows), e))?
            {
                ValueRef::Null => 0,
                ValueRef::Integer(i) if ColKind::of_integer(i) == ColKind::WideInteger => {
                    ClassMask::INTEGER | ClassMask::WIDE_INTEGER
                }
                ValueRef::Integer(_) => ClassMask::INTEGER,
                ValueRef::Real(_) => ClassMask::REAL,
                ValueRef::Text(_) => ClassMask::TEXT,
                ValueRef::Blob(_) => ClassMask::BLOB,
            };
            *mask |= bit;
        }
        total_rows += 1;
    }

    Ok((masks.into_iter().map(ClassMask).collect(), total_rows))
}

pub(super) fn probe(
    conn: &Connection,
    table: &str,
    columns: &[String],
    bound: Option<u64>,
    path: &Path,
    cancellation: &ConversionCancellation,
) -> Result<(Vec<ClassMask>, u64, bool), IqlebError> {
    let (masks, scanned_rows) = if columns.len() > PROBE_CHUNK {
        stream_masks(conn, table, columns, bound, path, cancellation)?
    } else {
        column_masks(conn, table, columns, bound)
            .map_err(|e| value_error(conn, table, path, cancellation, None, e))?
    };
    let truncated = match bound {
        Some(rows) => {
            scanned_rows == rows
                && has_rows_past(conn, table, rows)
                    .map_err(|e| value_error(conn, table, path, cancellation, None, e))?
        }
        None => false,
    };
    Ok((masks, scanned_rows, truncated))
}
