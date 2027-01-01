use arrow::array::RecordBatch;
use arrow::datatypes::SchemaRef;
use arrow::error::ArrowError;
use arrow::ipc::reader::FileReader;
use std::fs::File;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};

use super::accumulate::Accumulated;
use super::errors::{library_refusal, panic_refusal, panic_text};
use super::masked::{is_nested_nulls, relaxed_schema};
use super::padded::{is_text_error, text_column, PaddedDictionaries};
use crate::read::guard::Budget;
use crate::IqlebError;

pub(super) fn guarded<T>(
    path: &Path,
    f: impl FnOnce() -> Result<T, IqlebError>,
) -> Result<T, IqlebError> {
    panic::catch_unwind(AssertUnwindSafe(|| {
        let _recovered = crate::panic_scope::enter();
        f()
    }))
    .unwrap_or_else(|payload| Err(panic_refusal(path, &panic_text(payload.as_ref()))))
}

pub(super) enum Source {
    Reader(FileReader<File>),
    Accumulated(File, Accumulated),
    Realigned(File, SchemaRef),
}

impl Source {
    pub(super) fn schema(&self) -> SchemaRef {
        match self {
            Self::Reader(reader) => reader.schema(),
            Self::Accumulated(_, accumulated) => accumulated.schema(),
            Self::Realigned(_, schema) => schema.clone(),
        }
    }

    fn file(&self) -> &File {
        match self {
            Self::Reader(reader) => reader.get_ref(),
            Self::Accumulated(file, _) => file,
            Self::Realigned(file, _) => file,
        }
    }
}

pub(super) struct IpcBatches {
    pub(super) source: Source,
    pub(super) index: usize,
    pub(super) padded: Option<PaddedDictionaries>,
    pub(super) path: PathBuf,
    pub(super) budget: Budget,
    pub(super) refusal: Option<IqlebError>,
}

impl Iterator for IpcBatches {
    type Item = Result<RecordBatch, IqlebError>;

    fn next(&mut self) -> Option<Self::Item> {
        let item = self.advance()?;
        Some(item.map_err(|error| {
            if let Some(refusal) = self.refusal.take() {
                return refusal;
            }
            let located = is_text_error(&error)
                .then(|| text_column(&self.path, Some(self.index - 1)))
                .flatten();
            located.unwrap_or_else(|| library_refusal(&self.path, error))
        }))
    }
}

impl IpcBatches {
    fn open_padded(&mut self, schema: SchemaRef, message: String) -> Option<PaddedDictionaries> {
        match PaddedDictionaries::open(self.source.file(), schema, message, &self.budget) {
            Ok(padded) => padded,
            Err(refusal) => {
                self.refusal = Some(refusal);
                None
            }
        }
    }

    fn advance(&mut self) -> Option<Result<RecordBatch, ArrowError>> {
        let index = self.index;
        self.index += 1;
        if let Some(padded) = &self.padded {
            return (index < padded.blocks.len()).then(|| padded.batch(self.source.file(), index));
        }
        let next = match &mut self.source {
            Source::Reader(reader) => reader.next()?,
            Source::Accumulated(file, accumulated) => accumulated.next(file, index)?,
            Source::Realigned(..) => return None,
        };
        match next {
            Err(ArrowError::InvalidArgumentError(message)) if message.contains("out of bounds") => {
                self.padded = self.open_padded(self.source.schema(), message.clone());
                match &self.padded {
                    Some(padded) => Some(padded.batch(self.source.file(), index)),
                    None => Some(Err(ArrowError::InvalidArgumentError(message))),
                }
            }
            Err(ArrowError::InvalidArgumentError(message)) if is_nested_nulls(&message) => {
                let strict = self.source.schema();
                self.padded = self
                    .open_padded(relaxed_schema(&strict), message.clone())
                    .map(|padded| padded.restoring(strict));
                match &self.padded {
                    Some(padded) => Some(padded.batch(self.source.file(), index)),
                    None => Some(Err(ArrowError::InvalidArgumentError(message))),
                }
            }
            item => Some(item),
        }
    }
}

pub(super) struct PanicGuardedBatches<I> {
    pub(super) inner: Option<I>,
    pub(super) path: PathBuf,
}

impl<I> Iterator for PanicGuardedBatches<I>
where
    I: Iterator<Item = Result<RecordBatch, IqlebError>>,
{
    type Item = Result<RecordBatch, IqlebError>;

    fn next(&mut self) -> Option<Self::Item> {
        let inner = self.inner.as_mut()?;
        match panic::catch_unwind(AssertUnwindSafe(|| {
            let _recovered = crate::panic_scope::enter();
            inner.next()
        })) {
            Ok(None) => {
                self.inner = None;
                None
            }
            Ok(item) => item,
            Err(payload) => {
                self.inner = None;
                Some(Err(panic_refusal(
                    &self.path,
                    &panic_text(payload.as_ref()),
                )))
            }
        }
    }
}
