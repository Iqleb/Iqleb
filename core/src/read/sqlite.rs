//! SQLite table reader.

mod charge;
mod connection;
mod errors;
mod probe;
mod stream;
mod tables;
mod values;

use arrow::datatypes::{Field, Schema, SchemaRef};
use rusqlite::limits::Limit;
use std::ops::{Deref, DerefMut};
use std::path::Path;
use std::sync::mpsc::sync_channel;
use std::sync::Arc;

use self::connection::connect;
#[cfg(test)]
use self::connection::{immutable_uri, windows_uri_path, OPENS};
#[cfg(all(test, target_os = "linux"))]
use self::errors::descriptor_io;
pub(crate) use self::errors::read_error;
use self::errors::{batch_limit, is_interrupted, table_error};
#[cfg(test)]
use self::errors::{oversized_column, value_error, REFUSAL_PROBES};
#[cfg(test)]
use self::probe::{column_masks, stream_masks};
use self::probe::{probe, ClassMask, InterruptGuard};
use self::stream::{pump, PumpMessage, Scan, SqliteBatches};
use self::tables::{
    columns, declared_types, is_view, shared_for, table_not_found, tables, Listing, Shared, Tables,
};
pub(in crate::read) use self::tables::{module_of, ShadowTables};
#[cfg(test)]
use self::tables::{quote_ident, tables_within, CHOICE_STEPS, LISTINGS};
pub(crate) use self::tables::{
    resolve_table, shared_catalog, shared_members, table_names, unavailable_tables,
};
pub use self::tables::{share_sqlite, sqlite_is_shared, table_names_within, SharedSqlite};
#[cfg(test)]
use self::values::ColumnBuilder;
use super::guard::Budget;
use super::{BatchSource, BATCH_SIZE};
use crate::cancel::{self, ConversionCancellation};
use crate::format::SheetSelector;
#[cfg(test)]
use crate::types::ColKind;
use crate::types::{check_duplicate_columns, UiType};
use crate::worker_fallback::{spawn_or_return, spooled, Batches};
use crate::{Detail, IqlebError, Note, Ours};
#[cfg(test)]
use rusqlite::types::ValueRef;
#[cfg(test)]
use rusqlite::Connection;
#[cfg(test)]
use std::path::PathBuf;
#[cfg(test)]
use std::sync::PoisonError;

const BATCH_QUEUE: usize = 2;

#[cfg(debug_assertions)]
fn pause_for_marker(marker: &str, path: &Path) -> Result<(), IqlebError> {
    let marker = Path::new(marker);
    let ready = marker.with_extension("ready");
    std::fs::write(&ready, b"").map_err(|e| IqlebError::io(path, e))?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !marker.exists() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    Ok(())
}

struct Pooled {
    conn: Option<rusqlite::Connection>,
    shared: Option<Arc<Shared>>,
}

impl Deref for Pooled {
    type Target = rusqlite::Connection;

    fn deref(&self) -> &Self::Target {
        let Some(conn) = &self.conn else {
            unreachable!("the connection is held until the drop");
        };
        conn
    }
}

impl DerefMut for Pooled {
    fn deref_mut(&mut self) -> &mut Self::Target {
        let Some(conn) = &mut self.conn else {
            unreachable!("the connection is held until the drop");
        };
        conn
    }
}

impl Drop for Pooled {
    fn drop(&mut self) {
        if let (Some(shared), Some(conn)) = (&self.shared, self.conn.take()) {
            shared.give_back(conn);
        }
    }
}

fn pooled(path: &Path, shared: Option<Arc<Shared>>) -> Result<Pooled, IqlebError> {
    let conn = match shared.as_deref().and_then(Shared::take) {
        Some(conn) => conn,
        None => {
            let conn = connect(path)?;
            conn.set_limit(
                Limit::SQLITE_LIMIT_LENGTH,
                i32::try_from(batch_limit()).unwrap_or(i32::MAX),
            )
            .map_err(|e| read_error(path, e))?;
            conn
        }
    };
    Ok(Pooled {
        conn: Some(conn),
        shared,
    })
}

pub(crate) fn with_metadata<T>(
    path: &Path,
    cancellation: &ConversionCancellation,
    query: impl FnOnce(&rusqlite::Connection) -> rusqlite::Result<T>,
) -> Result<T, IqlebError> {
    let mut conn = pooled(path, shared_for(path))?;
    let conn = InterruptGuard::on_cancel(&mut conn, path, cancellation)?;
    query(&conn).map_err(|e| {
        if is_interrupted(&e) && cancellation.is_cancelled() {
            return cancel::cancelled(path, cancel::PLANNING);
        }
        read_error(path, e)
    })
}

pub(crate) fn check_table(path: &Path, selector: Option<&SheetSelector>) -> Result<(), IqlebError> {
    let Ok(mut conn) = connect(path) else {
        return Ok(());
    };
    let Ok(listed) = tables(&mut conn, path) else {
        return Ok(());
    };
    choose_table(path, &conn, &listed, selector).map(drop)
}

fn choose_table(
    path: &Path,
    conn: &rusqlite::Connection,
    listed: &Tables,
    selector: Option<&SheetSelector>,
) -> Result<String, IqlebError> {
    let Tables {
        available: names,
        unavailable,
        ..
    } = listed;
    if let Some(SheetSelector::Name(name)) = selector {
        match listed.find(name) {
            Some(Listing::Available(at)) => return Ok(names[at].clone()),
            Some(Listing::Unavailable(at)) => {
                let (table, module) = &unavailable[at];
                return Err(IqlebError::ReadFailed {
                    path: path.display().to_string(),
                    detail: Detail::sqlite_refused(format!(
                        "table '{table}' needs the SQLite module '{module}', which this build of Iqleb doesn't include"
                    )),
                });
            }
            Some(Listing::Hidden) if names.is_empty() => {
                return Err(crate::inspect::no_readable_tables_error(path, unavailable))
            }
            Some(Listing::Hidden) => return Err(table_not_found(names, name)),
            None => {}
        }
    }
    resolve_table(names, selector).map_err(|error| match (selector, &error) {
        (Some(SheetSelector::Name(name)), IqlebError::TableNotFound { .. })
            if is_view(conn, name) =>
        {
            IqlebError::ReadFailed {
                path: path.display().to_string(),
                detail: Detail::sqlite_refused(format!(
                    "'{name}' is a view, and Iqleb converts tables, not views."
                )),
            }
        }
        _ if names.is_empty() => crate::inspect::no_readable_tables_error(path, unavailable),
        _ => error,
    })
}

pub(crate) fn open(
    path: &Path,
    selector: Option<&SheetSelector>,
    bounded: bool,
    cancellation: &ConversionCancellation,
) -> Result<BatchSource, IqlebError> {
    let budget = Budget::for_conversion(path);
    open_within(path, selector, bounded, cancellation, budget)
}

fn open_within(
    path: &Path,
    selector: Option<&SheetSelector>,
    bounded: bool,
    cancellation: &ConversionCancellation,
    budget: Budget,
) -> Result<BatchSource, IqlebError> {
    let shared = shared_for(path);
    let mut conn = pooled(path, shared.clone())?;
    // Holds one read transaction across metadata, mask inference and pump
    // (below), so a concurrent writer's commit between any of those steps is
    // never visible partway through: WAL pins the snapshot at the first read
    // in the transaction; rollback-journal mode holds a SHARED lock a
    // concurrent writer cannot upgrade past until this transaction ends.
    // There is no matching COMMIT/ROLLBACK: this connection is read-only, so
    // the two are equivalent, and SQLite rolls back any open transaction
    // when the connection closes — which covers every exit path, including
    // every `?` below, uniformly.
    conn.execute_batch("BEGIN DEFERRED")
        .map_err(|e| read_error(path, e))?;
    let listed = match &shared {
        Some(shared) => shared.tables(&mut conn, path)?,
        None => Arc::new(tables(&mut conn, path)?),
    };
    let table = choose_table(path, &conn, &listed, selector)?;
    let chosen = selector
        .is_none()
        .then(|| {
            let others = listed.available.len() - 1 + listed.unavailable.len();
            Note::sheet_chosen(&table, others, "table")
        })
        .flatten();

    let columns = columns(&conn, &table).map_err(|e| table_error(&conn, path, &table, e))?;
    if columns.is_empty() {
        return Err(IqlebError::EmptyInput {
            path: path.display().to_string(),
            detail: Detail::ours(Ours::TableHasNoColumns {
                table: table.clone(),
            }),
        });
    }
    check_duplicate_columns(columns.iter().map(|s| s.as_str()))?;

    let bound = bounded.then_some(BATCH_SIZE as u64);
    let probing = InterruptGuard::on_cancel(&mut conn, path, cancellation)?;
    let (mut masks, scanned_rows, truncated) =
        probe(&probing, &table, &columns, bound, path, cancellation)?;
    drop(probing);
    let total_rows = (!truncated).then_some(scanned_rows);
    let declared =
        declared_types(&conn, &table).map_err(|e| table_error(&conn, path, &table, e))?;
    for (mask, declared_type) in masks.iter_mut().zip(&declared) {
        if mask.0 == 0 {
            *mask = ClassMask::declared(declared_type);
        }
    }
    let ui_types: Vec<UiType> = masks.iter().map(|mask| mask.kind().to_ui()).collect();
    let schema: SchemaRef = Arc::new(Schema::new(
        columns
            .iter()
            .zip(&ui_types)
            .map(|(name, ui)| Field::new(name, ui.arrow_type(), true))
            .collect::<Vec<_>>(),
    ));

    #[cfg(debug_assertions)]
    if let Ok(marker) = std::env::var("IQLEB_SQLITE_TEST_PAUSE_AFTER_DISCOVERY") {
        pause_for_marker(&marker, path)?;
    }

    let (tx, rx) = sync_channel::<PumpMessage>(BATCH_QUEUE);
    let thread_schema = schema.clone();
    let thread_cancellation = cancellation.clone();
    let spawned = spawn_or_return(
        std::thread::Builder::new().name("iqleb-sqlite-read".to_string()),
        (conn, table, masks, budget),
        move |(conn, table, masks, budget)| {
            #[cfg(debug_assertions)]
            if std::env::var("IQLEB_SQLITE_TEST_EXIT_BEFORE_PUMP").as_deref() == Ok("1") {
                return;
            }
            let scan = Scan {
                table: &table,
                bound,
            };
            let mut emit = |batch, held| Ok(tx.send(PumpMessage::Batch(batch, held)).is_ok());
            let pumped = pump(
                &conn,
                scan,
                &thread_schema,
                &masks,
                &mut emit,
                &budget,
                &thread_cancellation,
            );
            drop(conn);
            match pumped {
                Ok(()) => {
                    let _ = tx.send(PumpMessage::Complete);
                }
                Err(error) => {
                    let _ = tx.send(PumpMessage::Failed(error));
                }
            }
        },
    );
    let batches: Batches = match spawned {
        Ok(worker) => Box::new(SqliteBatches {
            path: path.to_path_buf(),
            receiver: Some(rx),
            worker: Some(worker),
            finished: false,
            held: Vec::new(),
        }),
        Err((conn, table, masks, budget)) => spooled(&schema, |emit| {
            let scan = Scan {
                table: &table,
                bound,
            };
            pump(
                &conn,
                scan,
                &schema,
                &masks,
                &mut |batch, _charges| emit(batch),
                &budget,
                cancellation,
            )
        })?,
    };

    Ok(BatchSource {
        schema,
        total_rows,
        bytes_read: None,
        batches,
        note: chosen,
        metadata_stats: None,
    })
}

#[cfg(test)]
mod damaged_error_tests;

#[cfg(test)]
mod probe_cancellation;

#[cfg(all(test, target_os = "linux"))]
mod open_file_limit_tests;

#[cfg(test)]
mod tests;
