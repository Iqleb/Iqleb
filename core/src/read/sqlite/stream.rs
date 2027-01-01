use arrow::array::{ArrayRef, RecordBatch};
use arrow::datatypes::SchemaRef;
use rusqlite::fallible_streaming_iterator::FallibleStreamingIterator;
use rusqlite::types::ValueRef;
use rusqlite::Connection;
use std::path::Path;
use std::sync::mpsc::Receiver;
use std::thread::JoinHandle;

use super::charge::BatchCharge;
use super::errors::{batch_limit, oversized_cell, table_error, value_error};
use super::probe::{select_all, ClassMask};
use super::tables::quote_ident;
use super::values::{ColumnBuilder, COLUMN_BYTES};
use crate::cancel::{self, ConversionCancellation};
use crate::read::guard::{Budget, Charge, CopiedText};
use crate::read::BATCH_SIZE;
use crate::{Detail, IqlebError, Ours};

pub(super) enum PumpMessage {
    Batch(RecordBatch, Vec<Charge>),
    Failed(IqlebError),
    Complete,
}

pub(super) struct Scan<'a> {
    pub(super) table: &'a str,
    pub(super) bound: Option<u64>,
}

pub(super) fn pump(
    conn: &Connection,
    scan: Scan,
    schema: &SchemaRef,
    masks: &[ClassMask],
    emit: &mut dyn FnMut(RecordBatch, Vec<Charge>) -> Result<bool, IqlebError>,
    budget: &Budget,
    cancellation: &ConversionCancellation,
) -> Result<(), IqlebError> {
    let Scan { table, bound } = scan;
    let path = budget.path();
    let sql = select_all(table, bound);
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| table_error(conn, path, table, e))?;
    let mut rows = stmt
        .query([])
        .map_err(|e| table_error(conn, path, table, e))?;
    let mut scanned = 0u64;
    let mut row_waits = false;
    let mut copied = CopiedText::new(path, "generated or repeated values", stored_bytes(path)?);

    let batch_rows = BATCH_SIZE.min((8 * 1024 * 1024 / masks.len().max(1) / 8).max(1));
    let limit = batch_limit();
    loop {
        cancellation.checkpoint(path, cancel::SQLITE_STEP)?;
        let mut builders: Vec<ColumnBuilder> =
            masks.iter().copied().map(ColumnBuilder::new).collect();
        let column_cost = builders.len() as u64 * COLUMN_BYTES;
        let mut filled = 0usize;
        let mut bytes = 0usize;
        let mut charge = BatchCharge::new(budget, cancellation);
        while filled < batch_rows && bytes < limit / 2 {
            let located = |e| value_error(conn, table, path, cancellation, Some(scanned), e);
            if !std::mem::take(&mut row_waits) {
                rows.advance().map_err(located)?;
            }
            let Some(row) = rows.get() else { break };
            let mut row_bytes = 0usize;
            let mut cost = if filled == 0 { column_cost } else { 0 };
            for (col, builder) in builders.iter().enumerate() {
                let value = row.get_ref(col).map_err(located)?;
                if let ValueRef::Text(cell) | ValueRef::Blob(cell) = value {
                    row_bytes += cell.len();
                    if row_bytes > limit {
                        return Err(oversized_cell(
                            path,
                            table,
                            schema.field(col).name(),
                            row_bytes,
                        ));
                    }
                }
                cost += builder.cost(value);
            }
            if filled > 0 && charge.is_half_the_budget_with(cost) {
                row_waits = true;
                break;
            }
            charge.add(cost)?;
            copied.add(row_bytes as u64)?;
            for (col, builder) in builders.iter_mut().enumerate() {
                builder
                    .append(row.get_ref(col).map_err(located)?, schema.field(col).name())
                    .map_err(|e| locate_row(e, conn, table, scanned))?;
            }
            bytes += row_bytes;
            filled += 1;
            scanned += 1;
        }
        if filled == 0 {
            return Ok(());
        }

        let columns: Vec<ArrayRef> = builders.into_iter().map(ColumnBuilder::finish).collect();
        let batch = RecordBatch::try_new(schema.clone(), columns)
            .map_err(|e| IqlebError::read_detail(path, Detail::foreign(e)))?;
        if !emit(batch, charge.into_charges())? {
            return Ok(());
        }
    }
}

fn stored_bytes(path: &Path) -> Result<u64, IqlebError> {
    let database = std::fs::metadata(path).map_err(|e| IqlebError::io(path, e))?;
    let mut log = std::fs::canonicalize(path)
        .map_err(|e| IqlebError::io(path, e))?
        .into_os_string();
    log.push("-wal");
    let log = std::fs::metadata(log).map_or(0, |log| log.len());
    Ok(database.len().saturating_add(log))
}

pub(super) fn locate_row(
    mut error: IqlebError,
    conn: &Connection,
    table: &str,
    scanned: u64,
) -> IqlebError {
    if let IqlebError::ValueOutOfRange {
        column,
        detail: Detail::Ours(ours),
        ..
    } = &mut error
    {
        if let Ours::SqliteTextNotUtf8 {
            table: located,
            rowid,
            row,
            offset,
            byte,
        } = &mut **ours
        {
            *located = table.to_string();
            *row = scanned + 1;
            *rowid = confirmed_rowid(conn, table, column, scanned, *offset, *byte);
        }
    }
    error
}

pub(super) fn confirmed_rowid(
    conn: &Connection,
    table: &str,
    column: &str,
    scanned: u64,
    offset: usize,
    byte: u8,
) -> Option<i64> {
    let table = quote_ident(table);
    let rowid = conn
        .query_row(
            &format!("SELECT rowid FROM {table} ORDER BY rowid LIMIT 1 OFFSET {scanned}"),
            [],
            |row| row.get::<_, i64>(0),
        )
        .ok()?;
    let value = conn
        .query_row(
            &format!(
                "SELECT CAST({} AS BLOB) FROM {table} WHERE rowid = ?1",
                quote_ident(column)
            ),
            [rowid],
            |row| row.get::<_, Vec<u8>>(0),
        )
        .ok()?;
    let invalid_at = std::str::from_utf8(&value).err()?.valid_up_to();
    (invalid_at == offset && value[offset] == byte).then_some(rowid)
}

pub(super) struct SqliteBatches {
    pub(super) path: std::path::PathBuf,
    pub(super) receiver: Option<Receiver<PumpMessage>>,
    pub(super) worker: Option<JoinHandle<()>>,
    pub(super) finished: bool,
    pub(super) held: Vec<Charge>,
}

impl SqliteBatches {
    fn finish_worker(&mut self) -> bool {
        self.held.clear();
        self.receiver.take();
        let panicked = self
            .worker
            .take()
            .is_some_and(|worker| worker.join().is_err());
        self.finished = true;
        panicked
    }

    fn worker_failure(&self, panicked: bool) -> IqlebError {
        let detail = if panicked {
            "SQLite worker panicked before completing"
        } else {
            "SQLite worker terminated without signaling completion"
        };
        IqlebError::read_ours(&self.path, detail.to_string(), Detail::read_interrupted)
    }
}

impl Iterator for SqliteBatches {
    type Item = Result<RecordBatch, IqlebError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.finished {
            return None;
        }
        self.held.clear();
        let message = self.receiver.as_ref().expect("unfinished receiver").recv();
        match message {
            Ok(PumpMessage::Batch(batch, held)) => {
                self.held = held;
                Some(Ok(batch))
            }
            Ok(PumpMessage::Failed(error)) => {
                let panicked = self.finish_worker();
                Some(Err(if panicked {
                    self.worker_failure(true)
                } else {
                    error
                }))
            }
            Ok(PumpMessage::Complete) => {
                let panicked = self.finish_worker();
                panicked.then(|| Err(self.worker_failure(true)))
            }
            Err(_) => {
                let panicked = self.finish_worker();
                Some(Err(self.worker_failure(panicked)))
            }
        }
    }
}

impl Drop for SqliteBatches {
    fn drop(&mut self) {
        if !self.finished {
            self.finish_worker();
        }
    }
}
