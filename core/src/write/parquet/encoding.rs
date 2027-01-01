use arrow::array::{Array, ArrayRef, RecordBatch};
use parquet::arrow::arrow_writer::{compute_leaves, ArrowColumnChunk, ArrowRowGroupWriterFactory};
use parquet::errors::ParquetError;
use parquet::file::writer::SerializedFileWriter;
use parquet::schema::types::SchemaDescPtr;
use std::cmp::Reverse;
use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::BufWriter;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::batches::group_batch_bytes;
use super::flat::{FlatChunk, FlatEncoder};
use super::refusals::{encode_failure, workers_terminated};
use super::{pages, Destination};
use crate::convert::admission::{too_large, Credit, Credits};
use crate::IqlebError;

pub(super) type EncodedResult = (usize, Result<Vec<EncodedColumn>, IqlebError>);

type Arrays = Mutex<Vec<ArrayRef>>;

pub(super) struct RowGroupJob {
    pub(super) index: usize,
    columns: Vec<Arrays>,
    workspace_bytes: usize,
    order: Vec<usize>,
    taken: AtomicUsize,
    chunks: Mutex<Vec<(usize, Option<FlatChunk>)>>,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl RowGroupJob {
    pub(super) fn new(index: usize, batches: Vec<RecordBatch>, workspace_bytes: usize) -> Self {
        let columns = batches.first().map_or(0, RecordBatch::num_columns);
        let mut order = (0..columns).collect::<Vec<_>>();
        order.sort_by_cached_key(|&at| {
            Reverse(batches.iter().fold(0, |bytes, batch| {
                bytes + batch.column(at).get_array_memory_size()
            }))
        });
        let arrays = |at| {
            batches
                .iter()
                .map(|batch| batch.column(at).clone())
                .collect()
        };
        Self {
            index,
            columns: (0..columns).map(|at| Mutex::new(arrays(at))).collect(),
            workspace_bytes,
            order,
            taken: AtomicUsize::new(0),
            chunks: Mutex::default(),
        }
    }
}

pub(super) enum EncodedColumn {
    Flat(FlatChunk, pages::PageCharge),
    Arrow(ArrowColumnChunk),
}

pub(super) struct GroupEncoder {
    slots: Vec<(ArrowRowGroupWriterFactory, Arc<pages::PageBudget>)>,
    schema: arrow::datatypes::SchemaRef,
    columns: SchemaDescPtr,
    flat: Option<FlatEncoder>,
    metadata: Arc<pages::MetadataBudget>,
}

pub(super) struct Encoding<'a> {
    pub(super) inline: Option<GroupEncoder>,
    pub(super) job_txs: Vec<SyncSender<Arc<RowGroupJob>>>,
    pub(super) shares_columns: bool,
    pub(super) result_rx: Receiver<EncodedResult>,
    pub(super) finished: HashMap<usize, Result<Vec<EncodedColumn>, IqlebError>>,
    pub(super) next: usize,
    pub(super) sent: usize,
    pub(super) credits: VecDeque<Credit>,
    pub(super) window: Arc<Credits>,
    pub(super) minimum_bytes: usize,
    pub(super) admission_bytes: usize,
    pub(super) budget: usize,
    pub(super) columns: usize,
    pub(super) file_writer: &'a mut SerializedFileWriter<BufWriter<File>>,
    pub(super) dest: Destination<'a>,
}

impl Encoding<'_> {
    pub(super) fn dispatch(&mut self, batches: Vec<RecordBatch>) -> Result<(), IqlebError> {
        let input_bytes = batches.iter().fold(0usize, |sum, batch| {
            sum.saturating_add(group_batch_bytes(batch))
        });
        let workspace_bytes = input_bytes
            .saturating_mul(4)
            .saturating_add(self.minimum_bytes);
        let charge = input_bytes.saturating_add(workspace_bytes);
        if charge > self.admission_bytes {
            return Err(too_large(
                self.dest.display,
                "Parquet row group",
                charge,
                self.admission_bytes,
            ));
        }
        if let Some(inline) = &mut self.inline {
            let index = self.sent;
            self.sent += 1;
            let encoded = catch_unwind(AssertUnwindSafe(|| {
                let job = RowGroupJob::new(index, batches, workspace_bytes);
                inline.encode(&job).map_err(|error| {
                    encode_failure(self.dest, self.budget, self.columns, index + 1, error)
                })
            }))
            .unwrap_or_else(|_| Err(workers_terminated(self.dest)));
            return match encoded.transpose() {
                Some(encoded) => self.record((index, encoded)),
                None => Ok(()),
            };
        }
        let credit = loop {
            if let Some(credit) = self.window.try_acquire(charge) {
                break credit;
            }
            if !self.receive()? {
                return Err(workers_terminated(self.dest));
            }
        };
        let index = credit.index;
        self.credits.push_back(credit);
        self.sent += 1;
        let job = Arc::new(RowGroupJob::new(index, batches, workspace_bytes));
        let jobs = self.job_txs.len();
        for worker in 0..jobs {
            let takes_part = self.shares_columns || worker == index % jobs;
            if takes_part && self.job_txs[worker].send(job.clone()).is_err() {
                while self.receive()? {}
                return Err(workers_terminated(self.dest));
            }
        }
        Ok(())
    }

    fn retire(&mut self) -> Result<(), IqlebError> {
        while let Some(result) = self.finished.remove(&self.next) {
            let chunks = result?;
            let mut rg_writer = self
                .file_writer
                .next_row_group()
                .map_err(|e| IqlebError::write_error(self.dest.display, e))?;
            for chunk in chunks {
                match chunk {
                    EncodedColumn::Flat(chunk, _charge) => {
                        rg_writer.append_column(&chunk.data, chunk.close)
                    }
                    EncodedColumn::Arrow(chunk) => chunk.append_to_row_group(&mut rg_writer),
                }
                .map_err(|e| IqlebError::write_error(self.dest.display, e))?;
            }
            rg_writer
                .close()
                .map_err(|e| IqlebError::write_error(self.dest.display, e))?;
            self.next += 1;
        }
        while self
            .credits
            .front()
            .is_some_and(|credit| credit.index < self.next)
        {
            self.credits.pop_front();
        }
        Ok(())
    }

    fn record(&mut self, (index, result): EncodedResult) -> Result<(), IqlebError> {
        record_outcome(
            &mut self.finished,
            self.next,
            self.sent,
            index,
            result,
            self.dest,
        )?;
        self.retire()
    }

    pub(super) fn collect_available(&mut self) -> Result<(), IqlebError> {
        while let Ok(result) = self.result_rx.try_recv() {
            self.record(result)?;
        }
        Ok(())
    }

    pub(super) fn receive(&mut self) -> Result<bool, IqlebError> {
        match self.result_rx.recv() {
            Ok(result) => {
                self.record(result)?;
                Ok(true)
            }
            Err(_) if self.next == self.sent => Ok(false),
            Err(_) => Err(workers_terminated(self.dest)),
        }
    }
}

pub(super) fn record_outcome(
    finished: &mut HashMap<usize, Result<Vec<EncodedColumn>, IqlebError>>,
    next_to_write: usize,
    total: usize,
    index: usize,
    result: Result<Vec<EncodedColumn>, IqlebError>,
    dest: Destination<'_>,
) -> Result<(), IqlebError> {
    if index < next_to_write || finished.contains_key(&index) || index >= total {
        return Err(workers_terminated(dest));
    }
    finished.insert(index, result);
    Ok(())
}

impl GroupEncoder {
    pub(super) fn new(
        file_writer: &SerializedFileWriter<BufWriter<File>>,
        schema: arrow::datatypes::SchemaRef,
        flat: Option<FlatEncoder>,
        budgets: &[Arc<pages::PageBudget>],
        metadata: Arc<pages::MetadataBudget>,
    ) -> Self {
        let slots = budgets.iter().map(|budget| {
            let store = pages::BudgetedPages(budget.clone(), metadata.clone());
            let factory = ArrowRowGroupWriterFactory::new(file_writer, schema.clone())
                .with_page_store_factory(Arc::new(store));
            (factory, budget.clone())
        });
        Self {
            slots: slots.collect(),
            schema,
            columns: Arc::new(file_writer.schema_descr().clone()),
            flat,
            metadata,
        }
    }

    pub(super) fn encode(
        &mut self,
        job: &RowGroupJob,
    ) -> Result<Option<Vec<EncodedColumn>>, ParquetError> {
        let Some(flat) = &mut self.flat else {
            return self.finish(job, Vec::new()).map(Some);
        };
        while let Some(&at) = job.order.get(job.taken.fetch_add(1, Ordering::Relaxed)) {
            let arrays = std::mem::take(&mut *locked(&job.columns[at]));
            let chunk = flat.encode(&self.columns.column(at), &arrays, at);
            if chunk.is_none() {
                *locked(&job.columns[at]) = arrays;
            } else {
                drop(arrays);
            }
            let mut chunks = locked(&job.chunks);
            chunks.push((at, chunk));
            if chunks.len() == job.order.len() {
                let mut chunks = std::mem::take(&mut *chunks);
                chunks.sort_unstable_by_key(|(at, _)| *at);
                return self.finish(job, chunks).map(Some);
            }
        }
        Ok(None)
    }

    fn finish(
        &self,
        job: &RowGroupJob,
        chunks: Vec<(usize, Option<FlatChunk>)>,
    ) -> Result<Vec<EncodedColumn>, ParquetError> {
        let (factory, pages) = &self.slots[job.index % self.slots.len()];
        let encoded = chunks
            .into_iter()
            .map(|(at, chunk)| {
                chunk
                    .map(|chunk| {
                        let column = self.columns.column(at);
                        pages::PageCharge::take(pages, &column, chunk.blobs, chunk.data.len())
                            .map(|charge| EncodedColumn::Flat(chunk, charge))
                    })
                    .transpose()
            })
            .collect::<Result<Vec<_>, _>>()?;
        if !encoded.is_empty() && encoded.iter().all(Option::is_some) {
            self.metadata.reserve_stores(&self.columns)?;
            return encoded
                .into_iter()
                .flatten()
                .map(|column| self.reserved(column))
                .collect();
        }
        let mut writers = factory.create_column_writers(job.index)?;
        let mut columns = job
            .columns
            .iter()
            .map(|arrays| std::mem::take(&mut *locked(arrays)).into_iter())
            .collect::<Vec<_>>();
        while columns.iter().any(|arrays| arrays.len() > 0) {
            let mut column = writers.iter_mut();
            for (field, arrays) in self.schema.fields().iter().zip(&mut columns) {
                let Some(array) = arrays.next() else {
                    column.next();
                    continue;
                };
                for leaf in compute_leaves(field, &array)? {
                    column
                        .next()
                        .expect("one writer per schema leaf")
                        .write(&leaf)?;
                }
            }
            let bytes = writers.iter().fold(0usize, |sum, writer| {
                sum.saturating_add(writer.memory_size())
            });
            if bytes > job.workspace_bytes {
                return Err(pages::own_sentence(format!(
                    "Parquet encoder requires {bytes} bytes; limit is {} bytes",
                    job.workspace_bytes
                )));
            }
        }
        let flat = encoded.into_iter().chain(std::iter::repeat_with(|| None));
        writers
            .into_iter()
            .zip(flat)
            .map(|(writer, flat)| {
                self.reserved(match flat {
                    Some(column) => column,
                    None => EncodedColumn::Arrow(writer.close()?),
                })
            })
            .collect()
    }

    fn reserved(&self, column: EncodedColumn) -> Result<EncodedColumn, ParquetError> {
        self.metadata.reserve_column(match &column {
            EncodedColumn::Flat(chunk, _) => &chunk.close,
            EncodedColumn::Arrow(chunk) => chunk.close(),
        })?;
        Ok(column)
    }
}
