use arrow::array::RecordBatch;
use arrow::datatypes::SchemaRef;
use arrow::ipc::reader::StreamReader;
use arrow::ipc::writer::StreamWriter;
use std::io::{BufReader, BufWriter, Seek};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{Builder, JoinHandle};

use crate::IqlebError;

#[cfg(test)]
mod tests;

pub(crate) type Batches = Box<dyn Iterator<Item = Result<RecordBatch, IqlebError>> + Send>;

pub(crate) type Emit<'a> = &'a mut dyn FnMut(RecordBatch) -> Result<bool, IqlebError>;

const SPOOL: &str = "the rows read without a worker thread";

#[cfg(test)]
thread_local! {
    pub(crate) static REFUSE_WORKERS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(crate) fn spawn_or_return<S: Send + 'static>(
    builder: Builder,
    state: S,
    work: impl FnOnce(S) + Send + 'static,
) -> Result<JoinHandle<()>, S> {
    #[cfg(test)]
    if REFUSE_WORKERS.get() {
        return Err(state);
    }
    let slot = Arc::new(Mutex::new(Some(state)));
    let theirs = Arc::clone(&slot);
    let spawned = builder.spawn(move || {
        let state = theirs.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(state) = state {
            work(state);
        }
    });
    spawned.map_err(|_| {
        slot.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            .expect("a worker that never started leaves its state behind")
    })
}

pub(crate) fn spooled(
    schema: &SchemaRef,
    fill: impl FnOnce(Emit) -> Result<(), IqlebError>,
) -> Result<Batches, IqlebError> {
    let unusable = |cause: &dyn std::fmt::Display| IqlebError::temp_unusable(SPOOL, cause);
    let mut file = crate::scratch::file().map_err(|e| unusable(&e))?;
    let mut writer =
        StreamWriter::try_new(BufWriter::new(&mut file), schema).map_err(|e| unusable(&e))?;
    let outcome = fill(&mut |batch| {
        writer
            .write(&batch)
            .map(|()| true)
            .map_err(|e| unusable(&e))
    });
    writer
        .into_inner()
        .map_err(|e| unusable(&e))?
        .into_inner()
        .map_err(|e| unusable(&e.into_error()))?;
    file.rewind().map_err(|e| unusable(&e))?;
    let reader = StreamReader::try_new(BufReader::new(file), None).map_err(|e| unusable(&e))?;
    Ok(Box::new(
        reader
            .map(move |batch| batch.map_err(|e| IqlebError::temp_unusable(SPOOL, e)))
            .chain(outcome.err().map(Err)),
    ))
}
