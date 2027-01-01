use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::sync::{Arc, Condvar, Mutex};

use arrow::array::{ArrayData, ArrayRef, RecordBatch, UInt64Array};
use arrow::buffer::NullBuffer;
use arrow::compute::take_record_batch;

use crate::{Detail, IqlebError, Ours};

pub(crate) const MIB: usize = 1024 * 1024;
pub(crate) const MAX_BATCH_BYTES: usize = 64 * MIB;

#[derive(Clone, Copy)]
pub(crate) struct Limits {
    pub items: usize,
    pub bytes: usize,
}

#[derive(Default)]
struct State {
    next: usize,
    retired: usize,
    bytes: usize,
    entries: VecDeque<(usize, bool)>,
    cancelled: bool,
    #[cfg(test)]
    peak_items: usize,
    #[cfg(test)]
    peak_bytes: usize,
}

pub(crate) struct Credits {
    limits: Limits,
    state: Mutex<State>,
    changed: Condvar,
}

pub(crate) struct Credit {
    window: Arc<Credits>,
    pub index: usize,
}

impl Credits {
    pub fn new(limits: Limits) -> Arc<Self> {
        assert!(limits.items > 0 && limits.bytes > 0);
        Arc::new(Self {
            limits,
            state: Mutex::new(State::default()),
            changed: Condvar::new(),
        })
    }

    fn reserve(self: &Arc<Self>, state: &mut State, bytes: usize) -> Option<Credit> {
        if state.cancelled
            || state.entries.len() == self.limits.items
            || bytes > self.limits.bytes - state.bytes
        {
            return None;
        }
        let index = state.next;
        state.next += 1;
        state.bytes += bytes;
        state.entries.push_back((bytes, false));
        #[cfg(test)]
        {
            state.peak_items = state.peak_items.max(state.entries.len());
            state.peak_bytes = state.peak_bytes.max(state.bytes);
        }
        Some(Credit {
            window: self.clone(),
            index,
        })
    }

    pub fn try_acquire(self: &Arc<Self>, bytes: usize) -> Option<Credit> {
        self.reserve(&mut self.state.lock().unwrap(), bytes)
    }

    pub fn claim(self: &Arc<Self>, charge: impl Fn(usize) -> Option<usize>) -> Option<Credit> {
        let mut state = self.state.lock().unwrap();
        loop {
            if state.cancelled {
                return None;
            }
            let bytes = charge(state.next)?;
            assert!(bytes <= self.limits.bytes);
            if let Some(credit) = self.reserve(&mut state, bytes) {
                return Some(credit);
            }
            state = self.changed.wait(state).unwrap();
        }
    }

    pub fn cancel(&self) {
        self.state.lock().unwrap().cancelled = true;
        self.changed.notify_all();
    }

    #[cfg(test)]
    pub fn snapshot(&self) -> (usize, usize, usize, usize) {
        let state = self.state.lock().unwrap();
        (
            state.entries.len(),
            state.bytes,
            state.peak_items,
            state.peak_bytes,
        )
    }
}

impl Drop for Credit {
    fn drop(&mut self) {
        let mut state = self.window.state.lock().unwrap();
        let offset = self.index - state.retired;
        state.entries[offset].1 = true;
        while state.entries.front().is_some_and(|(_, retired)| *retired) {
            state.bytes -= state.entries.pop_front().unwrap().0;
            state.retired += 1;
        }
        self.window.changed.notify_all();
    }
}

pub(crate) fn batch_bytes(batch: &RecordBatch) -> usize {
    let mut allocations = HashSet::new();
    for column in batch.columns() {
        collect_allocations(&column.to_data(), &mut allocations);
    }
    allocations
        .into_iter()
        .fold(
            std::mem::size_of::<RecordBatch>(),
            |bytes, (_, capacity)| bytes.saturating_add(capacity),
        )
        .saturating_add(
            batch
                .num_columns()
                .saturating_mul(std::mem::size_of::<ArrayRef>()),
        )
}

fn collect_allocations(data: &ArrayData, allocations: &mut HashSet<(NonNull<u8>, usize)>) {
    for buffer in data
        .buffers()
        .iter()
        .chain(data.nulls().map(NullBuffer::buffer))
    {
        allocations.insert((buffer.data_ptr(), buffer.capacity()));
    }
    for child in data.child_data() {
        collect_allocations(child, allocations);
    }
}

pub(crate) struct Bounded<I> {
    batches: I,
    path: PathBuf,
    pending: Vec<(RecordBatch, bool)>,
    limit: usize,
    refuse_single_rows: bool,
}

pub(crate) fn bounded<I>(path: &Path, batches: I) -> Bounded<I> {
    Bounded {
        batches,
        path: path.to_path_buf(),
        pending: Vec::new(),
        limit: MAX_BATCH_BYTES,
        refuse_single_rows: true,
    }
}

pub(crate) fn bounded_to<I>(path: &Path, batches: I, limit: usize) -> Bounded<I> {
    Bounded {
        limit,
        refuse_single_rows: false,
        ..bounded(path, batches)
    }
}

impl<I: Iterator<Item = Result<RecordBatch, IqlebError>>> Iterator for Bounded<I> {
    type Item = Result<RecordBatch, IqlebError>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let (batch, owned) = match self.pending.pop() {
                Some(entry) => entry,
                None => match self.batches.next()? {
                    Ok(batch) => (batch, true),
                    Err(error) => return Some(Err(error)),
                },
            };
            let batch = if owned {
                batch
            } else {
                let rows = UInt64Array::from_iter_values(0..batch.num_rows() as u64);
                match take_record_batch(&batch, &rows) {
                    Ok(batch) => batch,
                    Err(error) => return Some(Err(IqlebError::read(&self.path, error))),
                }
            };
            let bytes = batch_bytes(&batch);
            if bytes <= self.limit {
                return Some(Ok(batch));
            }
            let rows = batch.num_rows();
            if rows < 2 && !self.refuse_single_rows {
                return Some(Ok(batch));
            }
            if rows < 2 {
                return Some(Err(too_large(
                    &self.path,
                    "pipeline batch",
                    bytes,
                    self.limit,
                )));
            }
            let step = rows.div_ceil(bytes.div_ceil(self.limit / 2).min(rows));
            self.pending.extend(
                (0..rows)
                    .step_by(step)
                    .rev()
                    .map(|start| (batch.slice(start, step.min(rows - start)), false)),
            );
        }
    }
}

fn memory_requirement(
    stage: &str,
    bytes: Option<usize>,
    limit: usize,
    suggest_mib: Option<u64>,
) -> Detail {
    Detail::ours(Ours::MemoryRequirement {
        stage: stage.to_string(),
        required_mib: bytes.map(|bytes| bytes.div_ceil(MIB) as u64),
        limit_mib: (limit / MIB) as u64,
        suggest_mib,
    })
}

pub(crate) fn too_large(path: &Path, stage: &str, bytes: usize, limit: usize) -> IqlebError {
    IqlebError::NeedsMemory {
        path: path.display().to_string(),
        detail: memory_requirement(stage, Some(bytes), limit, None),
    }
}

pub(crate) fn address_space_refusal(
    path: &Path,
    stage: &str,
    bytes: u64,
    limit: u64,
    files: u64,
) -> IqlebError {
    let overhead = iqleb_image::ADDRESS_SPACE_OVERHEAD_BYTES;
    let kilobytes = bytes
        .saturating_add(overhead)
        .div_ceil(1024)
        .saturating_mul(files);
    IqlebError::NeedsMemory {
        path: path.display().to_string(),
        detail: Detail::memory_limit_refused(format!(
            "{stage} requires {} MiB; the address-space limit (ulimit -v) binds and leaves {} MiB after {} MiB of overhead; raising it to {kilobytes} KiB or more would allow it",
            bytes.div_ceil(MIB as u64),
            limit / (MIB as u64),
            overhead / (MIB as u64),
        )),
    }
}

pub(crate) fn exceeds_limit(path: &Path, stage: &str, limit: usize) -> IqlebError {
    IqlebError::NeedsMemory {
        path: path.display().to_string(),
        detail: memory_requirement(stage, None, limit, None),
    }
}

pub(crate) fn over_budget(
    path: &Path,
    stage: &str,
    bytes: usize,
    limit: usize,
    budget: usize,
) -> IqlebError {
    IqlebError::NeedsMemory {
        path: path.display().to_string(),
        detail: memory_requirement(stage, Some(bytes), limit, Some(budget.div_ceil(MIB) as u64)),
    }
}

#[cfg(test)]
pub(crate) struct ReleaseGate(pub Arc<(Mutex<bool>, Condvar)>);

#[cfg(test)]
impl Drop for ReleaseGate {
    fn drop(&mut self) {
        *self.0 .0.lock().unwrap() = true;
        self.0 .1.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arrow::array::{Int64Array, StructArray};
    use arrow::buffer::{BooleanBuffer, Buffer, ScalarBuffer};
    use arrow::datatypes::{DataType, Field};

    fn refusal_detail(error: IqlebError) -> Detail {
        match error {
            IqlebError::NeedsMemory { detail, .. } => detail,
            other => panic!("expected needs-memory, got {other:?}"),
        }
    }

    #[test]
    fn too_large_refusal_is_a_structured_detail_with_unchanged_text() {
        let detail = refusal_detail(too_large(
            Path::new("a.csv"),
            "pipeline batch",
            300 * MIB + 1,
            256 * MIB,
        ));
        assert_eq!(detail.tag(), Some("memory-requirement"));
        assert_eq!(
            detail.params(),
            vec![
                ("stage", "pipeline batch".to_string()),
                ("requiredMib", "301".to_string()),
                ("limitMib", "256".to_string()),
            ]
        );
        assert_eq!(
            detail.to_string(),
            "pipeline batch requires 301 MiB; limit is 256 MiB"
        );
    }

    #[test]
    fn over_budget_refusal_suggests_a_budget_and_keeps_its_text() {
        let detail = refusal_detail(over_budget(
            Path::new("a.csv"),
            "conversion working set",
            256 * MIB,
            255 * MIB,
            256 * MIB,
        ));
        assert_eq!(detail.tag(), Some("memory-requirement"));
        assert_eq!(
            detail.params(),
            vec![
                ("stage", "conversion working set".to_string()),
                ("requiredMib", "256".to_string()),
                ("limitMib", "255".to_string()),
                ("suggestMib", "256".to_string()),
            ]
        );
        assert_eq!(
            detail.to_string(),
            "conversion working set requires 256 MiB; limit is 255 MiB. Close other apps and try again, or set IQLEB_MEMORY_BUDGET_MB to 256 or more to raise the limit."
        );
    }

    #[test]
    fn columns_sliced_from_one_allocation_are_charged_for_it_once() {
        let (columns, rows) = (32, 8192);
        let shared = Buffer::from_vec(vec![0_i64; columns * rows]);
        let batch = RecordBatch::try_from_iter((0..columns).map(|column| {
            let values = ScalarBuffer::new(shared.clone(), column * rows, rows);
            (
                column.to_string(),
                Arc::new(Int64Array::new(values, None)) as ArrayRef,
            )
        }))
        .unwrap();
        let charged = batch_bytes(&batch);
        assert!(
            (shared.capacity()..2 * shared.capacity()).contains(&charged),
            "{charged}"
        );
    }

    #[test]
    fn a_batch_whose_own_memory_exceeds_the_ceiling_is_still_over_it() {
        let rows = MAX_BATCH_BYTES / 24 + 1;
        let validity = BooleanBuffer::new(Buffer::from_vec(vec![0_u8; 8 * rows]), 0, rows);
        let values = Int64Array::new(vec![0_i64; rows].into(), Some(NullBuffer::new(validity)));
        let nested = StructArray::from(vec![(
            Arc::new(Field::new("child", DataType::Int64, false)),
            Arc::new(Int64Array::from(vec![0_i64; rows])) as ArrayRef,
        )]);
        let batch = RecordBatch::try_from_iter([
            ("values", Arc::new(values) as ArrayRef),
            ("nested", Arc::new(nested) as ArrayRef),
        ])
        .unwrap();
        assert!(batch_bytes(&batch) > MAX_BATCH_BYTES);
    }

    #[test]
    fn future_retirement_does_not_return_count_or_byte_credits() {
        let credits = Credits::new(Limits {
            items: 3,
            bytes: 100,
        });
        let first = credits.try_acquire(25).unwrap();
        let second = credits.try_acquire(50).unwrap();
        drop(second);
        assert!(credits.try_acquire(26).is_none());
        let third = credits.try_acquire(25).unwrap();
        assert!(credits.try_acquire(0).is_none());
        assert_eq!(credits.snapshot(), (3, 100, 3, 100));
        drop(first);
        assert_eq!(credits.snapshot().0, 1);
        assert_eq!(credits.snapshot().1, 25);
        drop(third);
        assert_eq!(credits.snapshot().1, 0);
    }

    #[test]
    fn cancelling_wakes_a_worker_waiting_for_byte_credits() {
        use std::sync::mpsc;
        use std::time::Duration;
        let credits = Credits::new(Limits {
            items: 8,
            bytes: 10,
        });
        let held = credits.try_acquire(10).unwrap();
        let worker_credits = credits.clone();
        let (started_tx, started_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            started_tx.send(()).unwrap();
            done_tx
                .send(worker_credits.claim(|_| Some(1)).is_none())
                .unwrap();
        });
        started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        credits.cancel();
        assert!(done_rx.recv_timeout(Duration::from_secs(5)).unwrap());
        worker.join().unwrap();
        drop(held);
        assert_eq!(credits.snapshot().1, 0);
    }

    #[test]
    fn oversized_batches_split_into_owned_slices_and_lone_rows_are_refused() {
        use arrow::array::BinaryArray;

        let row = vec![7_u8; 30 * MIB];
        let rows = BinaryArray::from_iter_values([&row[..], &row[..1], &row[..], &row[..]]);
        let lone = BinaryArray::from_iter_values([vec![1_u8; MAX_BATCH_BYTES]]);
        let batches = [rows, lone].map(|column| {
            Ok(RecordBatch::try_from_iter([("blob", Arc::new(column) as ArrayRef)]).unwrap())
        });
        let mut bounded = bounded(Path::new("blobs.db"), batches.into_iter());

        let mut lengths = Vec::new();
        while lengths.len() < 4 {
            let batch = bounded.next().unwrap().unwrap();
            assert!(batch_bytes(&batch) <= MAX_BATCH_BYTES);
            let column = batch
                .column(0)
                .as_any()
                .downcast_ref::<BinaryArray>()
                .unwrap();
            lengths.extend(column.iter().map(|value| value.unwrap().len()));
        }
        assert_eq!(lengths, [30 * MIB, 1, 30 * MIB, 30 * MIB]);
        assert!(matches!(
            bounded.next(),
            Some(Err(IqlebError::NeedsMemory { .. }))
        ));
    }
}
