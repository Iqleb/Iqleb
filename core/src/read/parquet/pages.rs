use arrow::array::RecordBatch;
use arrow::error::ArrowError;
use parquet::arrow::arrow_reader::{ArrowReaderMetadata, ParquetRecordBatchReaderBuilder};
use parquet::arrow::ProjectionMask;
use parquet::column::page::{Page, PageMetadata, PageReader};
use parquet::column::reader::{get_column_reader, ColumnReader};
use parquet::data_type::ByteArray;
use parquet::errors::ParquetError;
use parquet::file::metadata::RowGroupMetaData;
use parquet::file::properties::ReaderProperties;
use parquet::file::reader::RowGroupReader;
use parquet::file::serialized_reader::SerializedRowGroupReader;
use std::fs::File;
use std::ops::Range;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use super::errors::page_error;
use super::texts;
use crate::convert::admission::MIB;
use crate::read::guard::{Budget, Charge};
use crate::read::knockout;
use crate::read::text_leaves::text_leaves;
use crate::read::BATCH_SIZE;
use crate::{Detail, IqlebError, Ours, ParquetStage, TextUnit};

pub(super) struct PanicGuardedPages<I> {
    pub(super) inner: Option<I>,
    pub(super) stage: ParquetStage,
    pub(super) path: PathBuf,
    pub(super) metadata: ArrowReaderMetadata,
    pub(super) rows: u64,
    pub(super) expected_rows: u64,
}

impl<I> PanicGuardedPages<I> {
    fn settle(
        &mut self,
        item: Option<Result<RecordBatch, ArrowError>>,
    ) -> Option<Result<RecordBatch, IqlebError>> {
        let Some(item) = item else {
            return self.finish();
        };
        Some(match item {
            Ok(batch) => {
                let first_row = self.rows;
                self.rows += batch.num_rows() as u64;
                match texts::invalid_text(&batch) {
                    Some((column, row)) => {
                        Err(self
                            .located(first_row)
                            .unwrap_or_else(|| IqlebError::ReadFailed {
                                path: self.path.display().to_string(),
                                detail: Detail::ours(Ours::ColumnTextNotUtf8 {
                                    column,
                                    place: Some((TextUnit::Row, first_row + row as u64 + 1)),
                                }),
                            }))
                    }
                    None => Ok(batch),
                }
            }
            Err(error) => Err(self.failure(error)),
        })
    }

    fn finish(&mut self) -> Option<Result<RecordBatch, IqlebError>> {
        self.inner = None;
        (self.rows != self.expected_rows).then(|| {
            Err(IqlebError::InvalidData {
                path: self.path.display().to_string(),
                expected: Detail::name("Parquet"),
                detail: Detail::ours(Ours::ParquetFooterDamaged),
            })
        })
    }

    fn failure(&self, error: ArrowError) -> IqlebError {
        let error = match error {
            ArrowError::ExternalError(source) => match source.downcast::<IqlebError>() {
                Ok(refusal) => return *refusal,
                Err(source) => ArrowError::ExternalError(source),
            },
            other => other,
        };
        let located = match &error {
            ArrowError::ParquetError(message) if message.contains("non UTF-8 data") => {
                self.located(self.rows)
            }
            _ => None,
        };
        located.unwrap_or_else(|| page_error(&self.path, error))
    }

    fn located(&self, from_row: u64) -> Option<IqlebError> {
        guarded(&self.path, self.stage, || {
            Ok(text_column(&self.path, &self.metadata, from_row))
        })
        .ok()
        .flatten()
    }
}

impl<I> Iterator for PanicGuardedPages<I>
where
    I: Iterator<Item = Result<RecordBatch, ArrowError>>,
{
    type Item = Result<RecordBatch, IqlebError>;

    fn next(&mut self) -> Option<Self::Item> {
        let inner = self.inner.as_mut()?;
        if knockout::pages_guarded_disabled() {
            let item = inner.next();
            return self.settle(item);
        }
        match panic::catch_unwind(AssertUnwindSafe(|| {
            let _recovered = crate::panic_scope::enter();
            inner.next()
        })) {
            Ok(item) => self.settle(item),
            Err(_) => {
                self.inner = None;
                Some(Err(IqlebError::InvalidData {
                    path: self.path.display().to_string(),
                    expected: Detail::name("Parquet"),
                    detail: Detail::ours(Ours::panicked(self.stage)),
                }))
            }
        }
    }
}

const LOOKUP_CHUNK_BYTES: u64 = 16 * MIB as u64;
pub(super) const LOOKUP_PAGE_LEVELS: u32 = 2 * 1024 * 1024;
const LOOKUP_STAGE: &str = "the Parquet text lookup";

struct Gate {
    budget: Budget,
    dictionary: Vec<Charge>,
    pages: Vec<Charge>,
    held: u64,
    level_bytes: u64,
    refusal: Option<IqlebError>,
}

impl Gate {
    fn start_read(&mut self) {
        self.pages.clear();
        self.held = 0;
    }
}

struct GatedPages {
    inner: Box<dyn PageReader>,
    gate: Arc<Mutex<Gate>>,
}

impl PageReader for GatedPages {
    fn get_next_page(&mut self) -> parquet::errors::Result<Option<Page>> {
        let mut gate = self.gate.lock().unwrap();
        if !gate.pages.is_empty() && gate.held >= LOOKUP_CHUNK_BYTES {
            return Ok(None);
        }
        let Some(page) = self.inner.get_next_page()? else {
            return Ok(None);
        };
        if gate.level_bytes > 0
            && !matches!(page, Page::DictionaryPage { .. })
            && page.num_values() > LOOKUP_PAGE_LEVELS
        {
            return Err(ParquetError::General(LOOKUP_STAGE.to_owned()));
        }
        let bytes = page.buffer().len() as u64 + u64::from(page.num_values()) * gate.level_bytes;
        match gate.budget.reserve(LOOKUP_STAGE, bytes) {
            Ok(charge) if matches!(page, Page::DictionaryPage { .. }) => {
                gate.dictionary.push(charge)
            }
            Ok(charge) => {
                gate.pages.push(charge);
                gate.held += bytes;
            }
            Err(refusal) => {
                gate.refusal = Some(refusal);
                return Err(ParquetError::General(LOOKUP_STAGE.to_owned()));
            }
        }
        Ok(Some(page))
    }

    fn peek_next_page(&mut self) -> parquet::errors::Result<Option<PageMetadata>> {
        self.inner.peek_next_page()
    }

    fn skip_next_page(&mut self) -> parquet::errors::Result<()> {
        self.inner.skip_next_page()
    }

    fn at_record_boundary(&mut self) -> parquet::errors::Result<bool> {
        self.inner.at_record_boundary()
    }
}

impl Iterator for GatedPages {
    type Item = parquet::errors::Result<Page>;

    fn next(&mut self) -> Option<Self::Item> {
        self.get_next_page().transpose()
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Lookup {
    Row(u64),
    Clean,
    Unread,
}

fn first_bad_row(
    budget: &Budget,
    file: &Arc<File>,
    row_group: &RowGroupMetaData,
    leaf: usize,
) -> Result<Lookup, IqlebError> {
    let props = Arc::new(ReaderProperties::builder().build());
    let Ok(group) = SerializedRowGroupReader::new(file.clone(), row_group, None, props) else {
        return Ok(Lookup::Unread);
    };
    let Ok(pages) = group.get_column_page_reader(leaf) else {
        return Ok(Lookup::Unread);
    };
    let column = row_group.column(leaf);
    let descriptor = column.column_descr();
    let (max_def, max_rep) = (descriptor.max_def_level(), descriptor.max_rep_level());
    let level_bytes = if max_rep > 0 {
        3 * (size_of::<ByteArray>() + 2 * size_of::<i16>()) as u64
    } else {
        0
    };
    let gate = Arc::new(Mutex::new(Gate {
        budget: budget.clone(),
        dictionary: Vec::new(),
        pages: Vec::new(),
        held: 0,
        level_bytes,
        refusal: None,
    }));
    let ColumnReader::ByteArrayColumnReader(mut reader) = get_column_reader(
        column.column_descr_ptr(),
        Box::new(GatedPages {
            inner: pages,
            gate: gate.clone(),
        }),
    ) else {
        return Ok(Lookup::Unread);
    };
    let (mut values, mut defs, mut reps) = (Vec::new(), Vec::new(), Vec::new());
    let mut rows = 0;
    loop {
        gate.lock().unwrap().start_read();
        values.clear();
        defs.clear();
        reps.clear();
        let read = reader.read_records(BATCH_SIZE, Some(&mut defs), Some(&mut reps), &mut values);
        if let Some(refusal) = gate.lock().unwrap().refusal.take() {
            return Err(refusal);
        }
        let Ok((_, _, levels)) = read else {
            return Ok(Lookup::Unread);
        };
        if levels == 0 {
            return Ok(Lookup::Clean);
        }
        let mut next = values.iter();
        for level in 0..levels {
            rows += u64::from(max_rep == 0 || reps[level] == 0);
            if max_def == 0 || defs[level] == max_def {
                let Some(value) = next.next() else {
                    return Ok(Lookup::Unread);
                };
                if std::str::from_utf8(value.data()).is_err() {
                    return Ok(Lookup::Row(rows));
                }
            }
        }
    }
}

fn text_column(path: &Path, metadata: &ArrowReaderMetadata, from_row: u64) -> Option<IqlebError> {
    let (leaves, _) = text_leaves(metadata.schema(), None);
    let file = Arc::new(File::open(path).ok()?);
    let budget = Budget::for_conversion(path);
    let mut start = 0u64;
    for (group, row_group) in metadata.metadata().row_groups().iter().enumerate() {
        let first = start;
        start += row_group.num_rows().max(0) as u64;
        if start < from_row || first >= from_row + BATCH_SIZE as u64 {
            continue;
        }
        let error = |column: &String, place| IqlebError::ReadFailed {
            path: path.display().to_string(),
            detail: Detail::ours(Ours::ColumnTextNotUtf8 {
                column: column.clone(),
                place: Some(place),
            }),
        };
        for parts in leaves.chunk_by(|left, right| left.1 == right.1) {
            let mut unread = None;
            for (ordinal, span, column) in parts {
                match first_bad_row(&budget, &file, row_group, *ordinal) {
                    Ok(Lookup::Row(row)) => {
                        return Some(error(column, (TextUnit::Row, first + row)));
                    }
                    Ok(Lookup::Clean) => {}
                    Ok(Lookup::Unread) => unread = unread.or(Some((span, column))),
                    Err(refusal) => return Some(refusal),
                }
            }
            if let Some((span, column)) = unread {
                if let Some(place) = decoded_place(path, metadata, group, first, span) {
                    return Some(error(column, place));
                }
            }
        }
        for (_, span, column) in &leaves {
            if let Some(place) = decoded_place(path, metadata, group, first, span) {
                return Some(error(column, place));
            }
        }
    }
    None
}

fn decoded_place(
    path: &Path,
    metadata: &ArrowReaderMetadata,
    group: usize,
    first_row: u64,
    span: &Range<usize>,
) -> Option<(TextUnit, u64)> {
    let builder = ParquetRecordBatchReaderBuilder::new_with_metadata(
        File::open(path).ok()?,
        metadata.clone(),
    );
    let mask = ProjectionMask::leaves(builder.parquet_schema(), span.clone());
    let reader = builder
        .with_row_groups(vec![group])
        .with_projection(mask)
        .build()
        .ok()?;
    let mut rows = first_row;
    for batch in reader {
        match batch {
            Ok(batch) => {
                if let Some((_, row)) = texts::invalid_text(&batch) {
                    return Some((TextUnit::Row, rows + row as u64 + 1));
                }
                rows += batch.num_rows() as u64;
            }
            Err(ArrowError::ParquetError(message)) if message.contains("non UTF-8 data") => {
                return Some((TextUnit::RowGroup, group as u64));
            }
            Err(_) => {}
        }
    }
    None
}

pub(super) fn guarded<T>(
    path: &Path,
    stage: ParquetStage,
    f: impl FnOnce() -> Result<T, IqlebError>,
) -> Result<T, IqlebError> {
    if knockout::guarded_disabled() {
        return f();
    }
    match panic::catch_unwind(AssertUnwindSafe(|| {
        let _recovered = crate::panic_scope::enter();
        f()
    })) {
        Ok(result) => result,
        Err(_) => Err(IqlebError::InvalidData {
            path: path.display().to_string(),
            expected: Detail::name("Parquet"),
            detail: Detail::ours(Ours::panicked(stage)),
        }),
    }
}

#[cfg(test)]
mod tests;
