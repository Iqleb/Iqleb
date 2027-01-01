use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use bytes::Bytes;
use parquet::arrow::arrow_writer::{PageKey, PageStore, PageStoreArgs, PageStoreFactory};
use parquet::column::writer::ColumnCloseResult;
use parquet::errors::{ParquetError, Result};
use parquet::file::page_index::column_index::ColumnIndexMetaData;
use parquet::schema::types::{ColumnDescriptor, SchemaDescriptor};

#[derive(Debug)]
pub(super) struct PageBudget {
    used: AtomicUsize,
    limit: usize,
}

#[derive(Debug)]
pub(super) struct MetadataBudget {
    used: AtomicUsize,
    limit: usize,
}

#[derive(Debug)]
pub(super) struct MetadataLimit {
    pub required: usize,
    pub limit: usize,
}

impl std::fmt::Display for MetadataLimit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Parquet metadata exceeds {} bytes", self.limit)
    }
}

impl std::error::Error for MetadataLimit {}

#[derive(Debug)]
pub(super) struct OwnSentence(pub(super) String);

impl std::fmt::Display for OwnSentence {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for OwnSentence {}

pub(super) fn own_sentence(text: String) -> ParquetError {
    ParquetError::External(Box::new(OwnSentence(text)))
}

impl MetadataBudget {
    pub fn new(limit: usize) -> Arc<Self> {
        Arc::new(Self {
            used: AtomicUsize::new(0),
            limit,
        })
    }

    #[allow(deprecated)]
    fn reserve(&self, bytes: usize) -> Result<()> {
        self.used
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |used| {
                used.checked_add(bytes).filter(|&next| next <= self.limit)
            })
            .map(|_| ())
            .map_err(|used| {
                ParquetError::External(Box::new(MetadataLimit {
                    required: used.saturating_add(bytes),
                    limit: self.limit,
                }))
            })
    }

    fn reserve_store(&self, column: &ColumnDescriptor) -> Result<()> {
        let path_bytes = column
            .path()
            .parts()
            .iter()
            .fold(0usize, |sum, part| sum.saturating_add(part.len()));
        self.reserve(576usize.saturating_add(path_bytes.saturating_mul(4)))
    }

    pub fn reserve_stores(&self, schema: &SchemaDescriptor) -> Result<()> {
        schema
            .columns()
            .iter()
            .try_for_each(|column| self.reserve_store(column))
    }

    pub fn reserve_column(&self, closed: &ColumnCloseResult) -> Result<()> {
        let mut bytes = 0usize;
        if let Some(
            ColumnIndexMetaData::BYTE_ARRAY(index)
            | ColumnIndexMetaData::FIXED_LEN_BYTE_ARRAY(index),
        ) = &closed.column_index
        {
            bytes = index
                .min_values_iter()
                .chain(index.max_values_iter())
                .flatten()
                .fold(0usize, |sum, value| sum.saturating_add(value.len()));
        }
        if let Some(stats) = closed.metadata.statistics() {
            bytes = bytes
                .saturating_add(stats.min_bytes_opt().map_or(0, <[u8]>::len))
                .saturating_add(stats.max_bytes_opt().map_or(0, <[u8]>::len));
        }
        let page_count = closed
            .offset_index
            .as_ref()
            .map_or(0, |index| index.page_locations().len())
            .max(closed.column_index.as_ref().map_or(0, |index| {
                usize::try_from(index.num_pages()).unwrap_or(usize::MAX)
            }));
        let descriptor = closed.metadata.column_descr();
        let page_bytes = 128usize
            .saturating_add(descriptor.max_def_level() as usize * 32)
            .saturating_add(descriptor.max_rep_level() as usize * 32);
        self.reserve(
            bytes
                .saturating_mul(4)
                .saturating_add(page_count.saturating_mul(page_bytes)),
        )
    }
}

impl PageBudget {
    pub fn new(limit: usize) -> Arc<Self> {
        Arc::new(Self {
            used: AtomicUsize::new(0),
            limit,
        })
    }

    #[allow(deprecated)]
    fn admit(&self, charge: usize) -> Result<()> {
        self.used
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |used| {
                used.checked_add(charge).filter(|&next| next <= self.limit)
            })
            .map(|_| ())
            .map_err(|_| own_sentence(format!("encoded row group exceeds {} bytes", self.limit)))
    }
}

#[derive(Debug)]
pub(super) struct BudgetedPages(pub Arc<PageBudget>, pub Arc<MetadataBudget>);

impl PageStoreFactory for BudgetedPages {
    fn create(&self, args: &PageStoreArgs<'_>) -> Result<Box<dyn PageStore>> {
        self.1.reserve_store(args.column_descriptor())?;
        Ok(Box::new(Pages {
            charge: PageCharge(self.0.clone(), 0),
            page_metadata_bytes: page_metadata_bytes(args.column_descriptor()),
            blobs: Vec::new(),
        }))
    }
}

fn page_metadata_bytes(column: &ColumnDescriptor) -> usize {
    1024usize
        .saturating_add(column.max_def_level() as usize * 32)
        .saturating_add(column.max_rep_level() as usize * 32)
}

pub(super) struct PageCharge(Arc<PageBudget>, usize);

impl PageCharge {
    pub fn take(
        budget: &Arc<PageBudget>,
        column: &ColumnDescriptor,
        blobs: usize,
        bytes: usize,
    ) -> Result<Self> {
        let charge = blobs
            .saturating_mul(page_metadata_bytes(column))
            .saturating_add(bytes);
        budget.admit(charge)?;
        Ok(Self(budget.clone(), charge))
    }
}

impl Drop for PageCharge {
    fn drop(&mut self) {
        self.0.used.fetch_sub(self.1, Ordering::Relaxed);
    }
}

struct Pages {
    charge: PageCharge,
    page_metadata_bytes: usize,
    blobs: Vec<Bytes>,
}

impl PageStore for Pages {
    fn put(&mut self, value: Bytes) -> Result<PageKey> {
        let charge = value.len().saturating_add(self.page_metadata_bytes);
        self.charge.0.admit(charge)?;
        self.charge.1 += charge;
        let key = PageKey::new(self.blobs.len() as u64);
        self.blobs.reserve_exact(1);
        self.blobs.push(Bytes::copy_from_slice(&value));
        Ok(key)
    }

    fn take(&mut self, key: PageKey) -> Result<Bytes> {
        self.blobs
            .get_mut(key.get() as usize)
            .map(std::mem::take)
            .ok_or_else(|| own_sentence("invalid encoded page key".into()))
    }

    fn memory_size(&self) -> usize {
        self.charge.1
    }
}

#[cfg(test)]
mod tests;
