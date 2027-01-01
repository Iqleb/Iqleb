use arrow::array::RecordBatch;
use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;

use super::plan::ParallelPlan;
use super::reader::RangeReader;
#[cfg(debug_assertions)]
use super::sizing::env_u64;
use super::sizing::{
    chunk_charge, collect_chunk, BatchResult, DecodedChunk, CHANNEL_HEADROOM, PLAN_BYTES,
    TEXT_MEMORY_BYTES,
};
use super::stamp::changed_while_reading;
use crate::convert::admission::{Credit, Credits, Limits};
use crate::detail::Detail;
use crate::IqlebError;

pub(crate) fn run_chunks<D>(
    plan: ParallelPlan,
    decode: D,
) -> (
    Box<dyn Iterator<Item = Result<RecordBatch, IqlebError>> + Send>,
    Arc<AtomicU64>,
)
where
    D: Fn((u64, u64, usize), RangeReader) -> Vec<Result<RecordBatch, IqlebError>>
        + Send
        + Sync
        + 'static,
{
    let (iter, bytes) = start_chunks(plan, decode);
    (Box::new(iter), bytes)
}

pub(super) fn start_chunks<D>(plan: ParallelPlan, decode: D) -> (OrderedChunks, Arc<AtomicU64>)
where
    D: Fn((u64, u64, usize), RangeReader) -> Vec<Result<RecordBatch, IqlebError>>
        + Send
        + Sync
        + 'static,
{
    let ParallelPlan {
        path,
        file,
        ranges,
        jobs,
    } = plan;
    let initial_bytes = ranges.first().map(|r| r.0).unwrap_or(0);
    let bytes_read = Arc::new(AtomicU64::new(initial_bytes));
    let total = ranges.len();
    let ranges = Arc::new(ranges);
    let decode = Arc::new(decode);
    let credits = Credits::new(Limits {
        items: jobs.max(1) + CHANNEL_HEADROOM + 2,
        bytes: TEXT_MEMORY_BYTES - PLAN_BYTES,
    });
    let (tx, rx) = mpsc::sync_channel(jobs.max(1) + CHANNEL_HEADROOM);
    let mut workers = Vec::with_capacity(jobs.max(1));
    let mut no_first_worker = false;

    #[cfg(debug_assertions)]
    let exit_range =
        env_u64("IQLEB_TEXT_PARALLEL_TEST_EXIT_RANGE").and_then(|idx| usize::try_from(idx).ok());
    #[cfg(not(debug_assertions))]
    let exit_range = None;

    #[cfg(debug_assertions)]
    let test_marker = std::env::var_os("IQLEB_TEXT_PARALLEL_TEST_MARKER").map(PathBuf::from);

    let process: ChunkJob = {
        let ranges = ranges.clone();
        let path = path.clone();
        let bytes_read = bytes_read.clone();
        Arc::new(move |idx| {
            let range = ranges[idx];
            let (start, end, _) = range;
            let short = Arc::new(AtomicBool::new(false));
            let reader = RangeReader {
                file: file.clone(),
                position: start,
                end,
                short: short.clone(),
            };
            let decoded = catch_unwind(AssertUnwindSafe(|| {
                #[cfg(debug_assertions)]
                if idx == 0 {
                    if let Some(marker) = test_marker.as_ref() {
                        if let Err(error) = std::fs::write(marker, jobs.to_string()) {
                            return vec![Err(IqlebError::read_detail(
                                &path,
                                Detail::read_interrupted(format!(
                                    "parallel text test marker could not be written: {error}"
                                )),
                            ))];
                        }
                    }
                }
                if exit_range == Some(idx) {
                    return vec![Err(worker_failure(&path, false))];
                }
                let batches = decode(range, reader);
                if short.load(Ordering::Relaxed) {
                    return vec![Err(changed_while_reading(&path))];
                }
                batches
            }));
            let batches = decoded.unwrap_or_else(|_| vec![Err(worker_failure(&path, true))]);
            let batches = collect_chunk(&path, batches.into_iter());
            bytes_read.fetch_add(end - start, Ordering::Relaxed);
            batches
        })
    };

    for _ in 0..jobs.max(1) {
        let ranges = ranges.clone();
        let credits = credits.clone();
        let process = process.clone();
        let tx = tx.clone();
        let spawned = std::thread::Builder::new().spawn(move || loop {
            let Some(credit) = credits.claim(|idx| {
                ranges
                    .get(idx)
                    .and_then(|&(start, end, _)| chunk_charge(start, end))
            }) else {
                break;
            };
            let batches = process(credit.index);
            let failed = batches.iter().any(Result::is_err);
            if tx.send((credit, batches)).is_err() || failed {
                break;
            }
        });
        match spawned {
            Ok(worker) => workers.push(worker),
            Err(_) => {
                no_first_worker = workers.is_empty();
                break;
            }
        }
    }
    drop(tx);

    let iter = OrderedChunks {
        path,
        receiver: Some(rx),
        workers,
        inline: no_first_worker.then_some((process, ranges)),
        credits,
        pending: HashMap::new(),
        current: None,
        next_index: 0,
        total,
        finished: false,
    };
    (iter, bytes_read)
}

type ChunkRange = (u64, u64, usize);

type ChunkJob = Arc<dyn Fn(usize) -> Vec<BatchResult> + Send + Sync>;

pub(super) struct OrderedChunks {
    path: PathBuf,
    receiver: Option<mpsc::Receiver<DecodedChunk>>,
    workers: Vec<JoinHandle<()>>,
    inline: Option<(ChunkJob, Arc<Vec<ChunkRange>>)>,
    pub(super) credits: Arc<Credits>,
    pending: HashMap<usize, (std::vec::IntoIter<BatchResult>, Credit)>,
    current: Option<(std::vec::IntoIter<BatchResult>, Credit)>,
    next_index: usize,
    total: usize,
    finished: bool,
}

impl OrderedChunks {
    fn finish_workers(&mut self) -> bool {
        self.credits.cancel();
        self.receiver.take();
        let mut panicked = false;
        for worker in self.workers.drain(..) {
            if worker.join().is_err() {
                panicked = true;
            }
        }
        self.finished = true;
        panicked
    }
}

fn worker_failure(path: &Path, panicked: bool) -> IqlebError {
    let detail = if panicked {
        "parallel text worker panicked before all ranges completed"
    } else {
        "parallel text worker terminated before all ranges completed"
    };
    IqlebError::read_detail(path, Detail::read_interrupted(detail))
}

impl Iterator for OrderedChunks {
    type Item = Result<RecordBatch, IqlebError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.finished {
            return None;
        }
        loop {
            if let Some((current, _credit)) = &mut self.current {
                if let Some(item) = current.next() {
                    if item.is_err() {
                        self.finish_workers();
                    }
                    return Some(item);
                }
                self.current = None;
                self.next_index += 1;
            }
            if self.next_index >= self.total {
                let panicked = self.finish_workers();
                return panicked.then(|| Err(worker_failure(&self.path, true)));
            }
            if let Some(batches) = self.pending.remove(&self.next_index) {
                self.current = Some(batches);
                continue;
            }
            if let Some((process, ranges)) = &self.inline {
                let claimed = self.credits.claim(|idx| {
                    ranges
                        .get(idx)
                        .and_then(|&(start, end, _)| chunk_charge(start, end))
                });
                let Some(credit) = claimed else {
                    self.finish_workers();
                    return None;
                };
                let batches = process(credit.index);
                self.current = Some((batches.into_iter(), credit));
                continue;
            }
            match self.receiver.as_ref().expect("unfinished receiver").recv() {
                Ok((credit, batches)) => {
                    self.pending
                        .insert(credit.index, (batches.into_iter(), credit));
                }
                Err(_) => {
                    let panicked = self.finish_workers();
                    return Some(Err(worker_failure(&self.path, panicked)));
                }
            }
        }
    }
}

impl Drop for OrderedChunks {
    fn drop(&mut self) {
        if !self.finished {
            self.finish_workers();
        }
    }
}
