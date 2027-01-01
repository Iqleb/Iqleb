use std::any::Any;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, PoisonError};

use arrow::record_batch::RecordBatch;

use crate::cancel::ConversionCancellation;
use crate::{cancel, read, IqlebError};

use super::{admission, resources};

pub const PIPELINE_DEPTH: usize = 4;

pub(crate) const MAX_PARQUET_ENCODE_JOBS: usize = 4;

pub(crate) fn text_parquet_jobs(cores: usize) -> (usize, usize) {
    let cores = cores.max(1);
    if cores == 1 {
        return (1, 1);
    }
    let writer_jobs = (cores / 2).clamp(1, MAX_PARQUET_ENCODE_JOBS);
    (cores - writer_jobs, writer_jobs)
}

fn inline<T>(
    path: &Path,
    source: read::BatchSource,
    cancellation: &ConversionCancellation,
    write_output: impl FnOnce(read::BatchSource) -> Result<T, IqlebError>,
) -> Result<T, IqlebError> {
    let mut batches = source.batches;
    let path = path.to_path_buf();
    let cancellation = cancellation.clone();
    let mut finished = false;
    let checked = std::iter::from_fn(move || {
        if finished {
            return None;
        }
        if let Err(cancelled) = cancellation.checkpoint(&path, cancel::DECODE) {
            finished = true;
            return Some(Err(cancelled));
        }
        let batch = match catch_unwind(AssertUnwindSafe(|| {
            let _recovered = crate::panic_scope::enter();
            batches.next()
        })) {
            Ok(batch) => batch?.and_then(|decoded| {
                cancellation.checkpoint(&path, cancel::ENCODE)?;
                Ok(decoded)
            }),
            Err(payload) => Err(reader_panicked(
                &path,
                reader_panic_message(payload.as_ref()),
            )),
        };
        finished = batch.is_err();
        Some(batch)
    });
    write_output(read::BatchSource {
        batches: Box::new(checked),
        ..source
    })
}

pub fn pipelined<T>(
    path: &Path,
    source: read::BatchSource,
    cancellation: &ConversionCancellation,
    write_output: impl FnOnce(read::BatchSource) -> Result<T, IqlebError>,
) -> Result<T, IqlebError> {
    let source = read::BatchSource {
        batches: Box::new(admission::bounded(path, source.batches)),
        ..source
    };
    if resources::current().is_some_and(|allocation| allocation.pipeline_depth == 0) {
        return inline(path, source, cancellation, write_output);
    }
    let depth = resources::current().map_or(PIPELINE_DEPTH, |allocation| allocation.pipeline_depth);
    let read::BatchSource {
        schema,
        total_rows,
        bytes_read,
        batches,
        note: _,
        metadata_stats: _,
    } = source;
    let held = Mutex::new(Some(batches));
    std::thread::scope(|scope| {
        let credits = admission::Credits::new(admission::Limits {
            items: depth + 1,
            bytes: (depth + 1) * admission::MAX_BATCH_BYTES,
        });
        let (sender, receiver) = std::sync::mpsc::sync_channel(depth);
        let receiver = Arc::new(Mutex::new(Some(receiver)));
        let cleanup = PipelineCleanup {
            receiver: receiver.clone(),
            credits: credits.clone(),
        };
        let reader_cancellation = cancellation.clone();
        let held = &held;
        let spawned = std::thread::Builder::new().spawn_scoped(scope, move || {
            let mut batches = held.lock().unwrap_or_else(PoisonError::into_inner).take()?;
            loop {
                let credit = credits.claim(|_| Some(admission::MAX_BATCH_BYTES))?;
                if let Err(cancelled) = reader_cancellation.checkpoint(path, cancel::DECODE) {
                    let _ = sender.send((Err(cancelled), credit));
                    return None;
                }
                let next = match catch_unwind(AssertUnwindSafe(|| {
                    let _recovered = crate::panic_scope::enter();
                    batches.next()
                })) {
                    Ok(next) => next,
                    Err(payload) => {
                        let message = reader_panic_message(payload.as_ref());
                        let _ = sender.send((Err(reader_panicked(path, message.clone())), credit));
                        return Some(message);
                    }
                };
                let batch = next?;
                let stop = batch.is_err();
                if sender.send((batch, credit)).is_err() || stop {
                    return None;
                }
            }
        });
        let reader = match spawned {
            Ok(reader) => reader,
            Err(_) => {
                let batches = held.lock().unwrap_or_else(PoisonError::into_inner).take();
                return inline(
                    path,
                    read::BatchSource {
                        schema,
                        total_rows,
                        bytes_read,
                        batches: batches.expect("the reader never started"),
                        note: None,
                        metadata_stats: None,
                    },
                    cancellation,
                    write_output,
                );
            }
        };
        let result = write_output(read::BatchSource {
            schema,
            total_rows,
            bytes_read,
            batches: Box::new(QueuedBatches {
                receiver: Arc::clone(&receiver),
                current: None,
                cancellation: cancellation.clone(),
                path: path.to_path_buf(),
            }),
            note: None,
            metadata_stats: None,
        });
        drop(cleanup);
        let panicked = match reader.join() {
            Ok(panicked) => panicked,
            Err(payload) => Some(reader_panic_message(payload.as_ref())),
        };
        match (result, panicked) {
            // A reader panic reaches the writer as an error batch, so the
            // writer's failure is still the first real one.
            (Err(error), _) => Err(error),
            (Ok(_), Some(message)) => Err(reader_panicked(path, message)),
            (Ok(value), None) => Ok(value),
        }
    })
}

type BatchQueue =
    Arc<Mutex<Option<Receiver<(Result<RecordBatch, IqlebError>, admission::Credit)>>>>;

struct PipelineCleanup {
    receiver: BatchQueue,
    credits: Arc<admission::Credits>,
}

impl Drop for PipelineCleanup {
    fn drop(&mut self) {
        self.credits.cancel();
        self.receiver
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
    }
}

struct QueuedBatches {
    receiver: BatchQueue,
    current: Option<admission::Credit>,
    cancellation: ConversionCancellation,
    path: PathBuf,
}

impl Iterator for QueuedBatches {
    type Item = Result<RecordBatch, IqlebError>;

    fn next(&mut self) -> Option<Self::Item> {
        self.current.take();
        let (batch, credit) = self
            .receiver
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()?
            .recv()
            .ok()?;
        self.current = Some(credit);
        if batch.is_ok() {
            if let Err(cancelled) = self.cancellation.checkpoint(&self.path, cancel::ENCODE) {
                return Some(Err(cancelled));
            }
        }
        Some(batch)
    }
}

fn reader_panicked(path: &Path, message: String) -> IqlebError {
    IqlebError::read_detail(path, crate::Detail::read_refused(message))
}

pub(crate) fn reader_panic_message(payload: &(dyn Any + Send)) -> String {
    let what = payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "non-string panic payload".to_string());
    format!("the reader panicked while decoding a batch: {what}")
}
