use std::cell::Cell;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use super::admission::{over_budget, MAX_BATCH_BYTES, MIB};
use super::run::delimited;
use crate::cancel::{self, ConversionCancellation};
use crate::format::Family;
use crate::write::csv::{FORMAT_MEMORY_BYTES, MAX_FORMAT_JOBS};
use crate::write::parquet::ENCODE_MEMORY_BYTES;
use crate::{InputFormat, IqlebError, OutputFormat};

const READER_BYTES: usize = 128 * MIB;
const MIN_ENCODE_BYTES: usize = ENCODE_MEMORY_BYTES / 4;
const SMALL_INPUT_BYTES: u64 = 64 * 1024;
const SMALL_TEXT_BYTES: usize = 32 * MIB;
const SMALL_ENCODE_BYTES: usize = 80 * MIB;
pub(crate) const FILE_FLOOR: usize = READER_BYTES + ENCODE_MEMORY_BYTES;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResourceUsage {
    pub cpu_slots: usize,
    pub memory_bytes: usize,
    pub peak_cpu_slots: usize,
    pub peak_memory_bytes: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Allocation {
    pub cpu: usize,
    pub memory: usize,
    pub parquet_memory: usize,
    pub parquet: bool,
    pub to: OutputFormat,
    pub text_jobs: usize,
    pub parquet_jobs: usize,
    pub format_jobs: usize,
    pub pipeline_depth: usize,
}

#[derive(Default)]
struct State {
    usage: ResourceUsage,
    callbacks: usize,
    finished_callbacks: u64,
    disk_bytes: u64,
    disk_changes: u64,
}

pub struct ResourceArbiter {
    cpu: usize,
    memory: AtomicUsize,
    pinned: bool,
    sampler: fn() -> usize,
    state: Mutex<State>,
    changed: Condvar,
}

thread_local! {
    static JOBS: Cell<(usize, usize)> = const { Cell::new((1, 1)) };
    static SHARE: Cell<Option<(usize, usize)>> = const { Cell::new(None) };
    static ACTIVE: Cell<Option<Allocation>> = const { Cell::new(None) };
    static NESTED: Cell<bool> = const { Cell::new(false) };
    static BUDGET_TOTAL: Cell<Option<usize>> = const { Cell::new(None) };
    static POOLED: Cell<bool> = const { Cell::new(false) };
}

struct JobsGuard((usize, usize));

impl Drop for JobsGuard {
    fn drop(&mut self) {
        JOBS.set(self.0);
    }
}

struct ShareGuard(Option<(usize, usize)>, bool, Option<usize>);

impl Drop for ShareGuard {
    fn drop(&mut self) {
        SHARE.set(self.0);
        NESTED.set(self.1);
        BUDGET_TOTAL.set(self.2);
    }
}

pub(crate) struct Permit<'a> {
    arbiter: &'a ResourceArbiter,
    allocation: Allocation,
}

impl Drop for Permit<'_> {
    fn drop(&mut self) {
        ACTIVE.set(None);
        POOLED.set(false);
        let mut state = self.arbiter.state.lock().unwrap();
        state.usage.cpu_slots -= self.allocation.cpu;
        state.usage.memory_bytes -= self.allocation.memory;
        self.arbiter.changed.notify_all();
    }
}

pub(crate) struct DiskHold<'a> {
    arbiter: &'a ResourceArbiter,
    bytes: u64,
}

impl Drop for DiskHold<'_> {
    fn drop(&mut self) {
        let mut state = self.arbiter.state.lock().unwrap();
        state.disk_bytes -= self.bytes;
        state.disk_changes += 1;
        self.arbiter.changed.notify_all();
    }
}

type DiskGrant<'a> = (Option<u64>, Option<DiskHold<'a>>);

pub(crate) fn reserve_disk(
    input: &Path,
    needed: u64,
    cancellation: &ConversionCancellation,
    free: impl Fn() -> Option<u64>,
) -> Result<DiskGrant<'static>, IqlebError> {
    if POOLED.get() {
        process_resources().reserve_disk(input, needed, cancellation, free)
    } else {
        Ok((free(), None))
    }
}

struct CallbackGuard<'a>(&'a ResourceArbiter);

impl Drop for CallbackGuard<'_> {
    fn drop(&mut self) {
        let mut state = self.0.state.lock().unwrap();
        state.callbacks -= 1;
        state.finished_callbacks += 1;
        self.0.changed.notify_all();
    }
}

pub(crate) fn current() -> Option<Allocation> {
    ACTIVE.get()
}

fn bound_by_address_space(bytes: usize, files: usize) -> usize {
    crate::address_space::usable_share(files as u64).map_or(bytes, |usable| {
        bytes.min(usize::try_from(usable).unwrap_or(usize::MAX))
    })
}

pub(crate) fn memory_budget() -> usize {
    BUDGET_TOTAL
        .get()
        .unwrap_or_else(|| process_resources().memory.load(Ordering::SeqCst))
        .max(1)
}

pub(crate) fn batch_memory() -> Option<usize> {
    BUDGET_TOTAL.get()
}

pub(crate) fn unbound_memory_share() -> usize {
    SHARE
        .get()
        .map_or_else(
            || process_resources().memory.load(Ordering::SeqCst),
            |(_, memory)| memory,
        )
        .max(1)
}

pub(crate) fn memory_share() -> usize {
    bound_by_address_space(unbound_memory_share(), concurrent_files()).max(1)
}

pub(crate) fn address_space_binds_share() -> Option<usize> {
    let files = concurrent_files();
    let usable = crate::address_space::usable_share(files as u64)?;
    (usable < unbound_memory_share() as u64).then_some(files)
}

pub(crate) fn concurrent_files() -> usize {
    JOBS.get().0
}

pub(crate) fn advised_files(share: usize) -> usize {
    if share > FILE_FLOOR {
        JOBS.get().1
    } else {
        1
    }
}

pub(crate) fn configured_memory() -> Option<usize> {
    positive_env("IQLEB_MEMORY_BUDGET_MB").and_then(|mb| mb.checked_mul(MIB))
}

fn positive_env(name: &str) -> Option<usize> {
    std::env::var(name)
        .ok()?
        .trim()
        .parse()
        .ok()
        .filter(|&n| n > 0)
}

#[derive(Clone, Copy)]
enum Accepted {
    Whole,
    Positive,
    Mebibytes,
    Bytes,
}

const TUNING_VARIABLES: [(&str, Accepted, &str); 5] = [
    (
        "IQLEB_MEMORY_BUDGET_MB",
        Accepted::Mebibytes,
        "a whole number of MiB greater than zero",
    ),
    (
        "IQLEB_CPU_BUDGET",
        Accepted::Positive,
        "a whole number greater than zero",
    ),
    ("IQLEB_PARQUET_JOBS", Accepted::Whole, "a whole number"),
    (
        "IQLEB_TEXT_PARALLEL_JOBS",
        Accepted::Whole,
        "a whole number",
    ),
    (
        "IQLEB_STDIN_STAGE_MAX_BYTES",
        Accepted::Bytes,
        "a whole number of bytes greater than zero",
    ),
];

impl Accepted {
    fn admits(self, raw: &str) -> bool {
        let trimmed = raw.trim();
        match self {
            Self::Whole => trimmed.parse::<usize>().is_ok(),
            Self::Positive => trimmed.parse::<usize>().is_ok_and(|n| n > 0),
            Self::Mebibytes => trimmed
                .parse::<usize>()
                .is_ok_and(|mb| mb > 0 && mb.checked_mul(MIB).is_some()),
            Self::Bytes => raw.parse::<u64>().is_ok_and(|n| n > 0),
        }
    }
}

pub fn invalid_tuning_environment() -> Option<String> {
    TUNING_VARIABLES.iter().find_map(|&(name, accepted, form)| {
        let raw = std::env::var_os(name)?;
        let text = raw.to_string_lossy();
        (!raw.is_empty() && !accepted.admits(&text))
            .then(|| format!("{name} must be {form} (got '{text}')."))
    })
}

fn sample_memory() -> usize {
    memory_from_budget(crate::read::guard::measured_memory_budget())
}

pub(crate) fn memory_from_budget(budget: Option<u64>) -> usize {
    budget.map_or(usize::MAX, |bytes| {
        usize::try_from(bytes).unwrap_or(usize::MAX)
    })
}

pub fn process_resources() -> &'static ResourceArbiter {
    static PROCESS: OnceLock<ResourceArbiter> = OnceLock::new();
    PROCESS.get_or_init(|| {
        let available = std::thread::available_parallelism().map_or(1, |n| n.get());
        let cpu = positive_env("IQLEB_CPU_BUDGET")
            .unwrap_or(available)
            .min(available);
        match configured_memory() {
            Some(memory) => ResourceArbiter::new(cpu, memory),
            None => ResourceArbiter::with_memory_source(cpu, sample_memory),
        }
    })
}

impl ResourceArbiter {
    pub fn new(cpu_slots: usize, memory_bytes: usize) -> Self {
        Self::with_parts(cpu_slots, memory_bytes, true, || 0)
    }

    fn with_parts(
        cpu_slots: usize,
        memory_bytes: usize,
        pinned: bool,
        sampler: fn() -> usize,
    ) -> Self {
        Self {
            cpu: cpu_slots.max(1),
            memory: AtomicUsize::new(memory_bytes),
            pinned,
            sampler,
            state: Mutex::new(State::default()),
            changed: Condvar::new(),
        }
    }

    pub(crate) fn with_memory_source(cpu_slots: usize, sampler: fn() -> usize) -> Self {
        Self::with_parts(cpu_slots, sampler(), false, sampler)
    }

    fn measure(&self) -> usize {
        if !self.pinned {
            let state = self.state.lock().unwrap();
            if state.usage.memory_bytes == 0 {
                self.memory.store((self.sampler)(), Ordering::SeqCst);
            }
        }
        self.memory.load(Ordering::SeqCst)
    }

    pub fn limits(&self) -> (usize, usize) {
        (
            self.cpu,
            bound_by_address_space(self.memory.load(Ordering::SeqCst), 1),
        )
    }

    pub fn usage(&self) -> ResourceUsage {
        self.state.lock().unwrap().usage
    }

    pub(crate) fn progress<'a, T: 'a>(
        &'a self,
        mut callback: impl FnMut(T) + 'a,
    ) -> impl FnMut(T) + 'a {
        move |snapshot| {
            self.state.lock().unwrap().callbacks += 1;
            self.changed.notify_all();
            let _callback = CallbackGuard(self);
            callback(snapshot);
        }
    }

    pub fn map<T: Sync, R: Send>(
        &self,
        items: &[T],
        jobs: usize,
        work: impl Fn(&T) -> R + Sync,
    ) -> Vec<R> {
        let memory = self.measure();
        let unbudgeted = jobs.max(1).min(items.len().max(1)).min(self.cpu);
        let jobs = unbudgeted
            .min((memory / FILE_FLOOR).max(1))
            .min(crate::address_space::max_jobs().unwrap_or(usize::MAX));
        let nested = ACTIVE.get().is_some() || NESTED.get();
        crate::map_parallel(items, jobs, |item| {
            let _jobs = JobsGuard(JOBS.replace((jobs, unbudgeted)));
            let _share = ShareGuard(
                SHARE.replace(Some((self.cpu / jobs, memory / jobs))),
                NESTED.replace(nested),
                BUDGET_TOTAL.replace(Some(memory)),
            );
            work(item)
        })
    }

    fn plan(
        &self,
        input: &Path,
        to: OutputFormat,
        budget: usize,
    ) -> Result<Allocation, IqlebError> {
        let (cpu, memory) = SHARE.get().unwrap_or((self.cpu, budget));
        let mut allocation = Allocation::for_file(input, to, cpu.min(self.cpu), memory.min(budget));
        if allocation.memory > budget {
            allocation = Allocation::for_file(input, to, 1, budget);
        }
        if allocation.memory > budget && is_small_table(input, to) {
            allocation = Allocation::for_small_text(to, budget);
        }
        if allocation.memory > budget {
            return Err(over_budget(
                input,
                "conversion working set",
                allocation.memory,
                budget,
                allocation.memory,
            ));
        }
        allocation.memory = allocation
            .memory
            .max(image_decode_bytes(input, to).min(budget));
        Ok(allocation)
    }

    pub(crate) fn acquire(
        &self,
        input: &Path,
        to: OutputFormat,
        cancellation: &ConversionCancellation,
    ) -> Result<Permit<'_>, IqlebError> {
        if ACTIVE.get().is_some() || NESTED.get() {
            return Err(IqlebError::NeedsMemory {
                path: input.display().to_string(),
                detail: crate::Detail::resources_held("a conversion callback cannot start a nested conversion while holding process resources"),
            });
        }
        let mut budget = if SHARE.get().is_some() {
            self.memory.load(Ordering::SeqCst)
        } else {
            self.measure()
        };
        let mut allocation = self.plan(input, to, budget)?;
        let mut state = self.state.lock().unwrap();
        let mut callback_deadline = None;
        loop {
            if cancellation.is_cancelled() {
                return Err(cancel::cancelled(input, cancel::ADMISSION));
            }
            let current = self.memory.load(Ordering::SeqCst);
            if current != budget {
                drop(state);
                budget = current;
                allocation = self.plan(input, to, budget)?;
                state = self.state.lock().unwrap();
                continue;
            }
            if allocation.cpu <= self.cpu - state.usage.cpu_slots
                && allocation.memory <= budget.saturating_sub(state.usage.memory_bytes)
            {
                break;
            }
            state = self.wait(state, &mut callback_deadline).ok_or_else(|| {
                IqlebError::NeedsMemory {
                    path: input.display().to_string(),
                    detail: crate::Detail::resources_held("process conversion resources are held by an active progress callback; retry this file after the callback returns"),
                }
            })?;
        }
        state.usage.cpu_slots += allocation.cpu;
        state.usage.memory_bytes += allocation.memory;
        state.usage.peak_cpu_slots = state.usage.peak_cpu_slots.max(state.usage.cpu_slots);
        state.usage.peak_memory_bytes = state.usage.peak_memory_bytes.max(state.usage.memory_bytes);
        drop(state);
        ACTIVE.set(Some(allocation));
        POOLED.set(std::ptr::eq(self, process_resources()));
        Ok(Permit {
            arbiter: self,
            allocation,
        })
    }

    fn wait<'a>(
        &self,
        state: MutexGuard<'a, State>,
        callback_deadline: &mut Option<(u64, Instant)>,
    ) -> Option<MutexGuard<'a, State>> {
        if state.callbacks == 0 {
            return Some(self.changed.wait(state).unwrap());
        }
        let finished = state.finished_callbacks;
        callback_deadline.take_if(|(seen, _)| *seen != finished);
        let (_, deadline) = callback_deadline
            .get_or_insert_with(|| (finished, Instant::now() + Duration::from_millis(250)));
        let remaining = deadline.saturating_duration_since(Instant::now());
        (!remaining.is_zero()).then(|| self.changed.wait_timeout(state, remaining).unwrap().0)
    }

    fn reserve_disk(
        &self,
        input: &Path,
        needed: u64,
        cancellation: &ConversionCancellation,
        free: impl Fn() -> Option<u64>,
    ) -> Result<DiskGrant<'_>, IqlebError> {
        let mut callback_deadline = None;
        loop {
            cancellation.checkpoint(input, cancel::ADMISSION)?;
            let seen = self.state.lock().unwrap().disk_changes;
            let Some(available) = free() else {
                return Ok((None, None));
            };
            let mut state = self.state.lock().unwrap();
            if state.disk_changes != seen {
                continue;
            }
            if available.saturating_sub(state.disk_bytes) >= needed {
                state.disk_bytes += needed;
                state.disk_changes += 1;
                let hold = DiskHold {
                    arbiter: self,
                    bytes: needed,
                };
                return Ok((Some(available), Some(hold)));
            }
            if state.disk_bytes == 0 {
                return Ok((Some(available), None));
            }
            while state.disk_changes == seen {
                cancellation.checkpoint(input, cancel::ADMISSION)?;
                state = match self.wait(state, &mut callback_deadline) {
                    Some(state) => state,
                    None => return Ok((Some(available), None)),
                };
            }
        }
    }
}

fn is_small(input: &Path) -> bool {
    !crate::Compression::from_path(input).is_compressed()
        && std::fs::metadata(input).is_ok_and(|metadata| metadata.len() <= SMALL_INPUT_BYTES)
}

fn is_small_table(input: &Path, to: OutputFormat) -> bool {
    let table =
        to.family() == Family::Tabular || matches!(to, OutputFormat::Pdf | OutputFormat::Markdown);
    table && InputFormat::from_path(input).is_ok_and(delimited) && is_small(input)
}

impl Allocation {
    fn for_small_text(to: OutputFormat, budget: usize) -> Self {
        let parquet = to == OutputFormat::Parquet;
        Self {
            cpu: 1,
            memory: budget.max(SMALL_TEXT_BYTES + if parquet { SMALL_ENCODE_BYTES } else { 0 }),
            parquet_memory: budget
                .saturating_sub(SMALL_TEXT_BYTES)
                .clamp(SMALL_ENCODE_BYTES, MIN_ENCODE_BYTES),
            parquet,
            to,
            text_jobs: 0,
            parquet_jobs: 0,
            format_jobs: 0,
            pipeline_depth: 0,
        }
    }

    fn for_file(input: &Path, to: OutputFormat, cpu: usize, memory: usize) -> Self {
        let parquet = to == OutputFormat::Parquet;
        let cpu = if SHARE.get().is_some() && is_small(input) {
            1
        } else {
            cpu
        };
        let parallel_text = InputFormat::from_path(input).is_ok_and(|format| match format {
            InputFormat::Csv | InputFormat::Tsv | InputFormat::Psv | InputFormat::Txt => !parquet,
            InputFormat::Jsonl => true,
            _ => false,
        }) && crate::read::text_parallel::eligible(input);
        let parquet_memory = memory
            .saturating_sub(READER_BYTES)
            .clamp(MIN_ENCODE_BYTES, ENCODE_MEMORY_BYTES);
        let mut allocation = Self {
            cpu: 1,
            memory: READER_BYTES + if parquet { parquet_memory } else { 0 },
            parquet_memory,
            parquet,
            to,
            text_jobs: 0,
            parquet_jobs: 0,
            format_jobs: 0,
            pipeline_depth: 0,
        };
        let extra_memory = memory.saturating_sub(allocation.memory);
        if cpu > 1 && extra_memory >= 2 * MAX_BATCH_BYTES {
            allocation.pipeline_depth =
                if extra_memory >= (super::PIPELINE_DEPTH + 1) * MAX_BATCH_BYTES {
                    super::PIPELINE_DEPTH
                } else {
                    1
                };
            allocation.cpu += 1;
            allocation.memory += (allocation.pipeline_depth + 1) * MAX_BATCH_BYTES;
        }
        let remaining = cpu.saturating_sub(allocation.cpu);
        let parallel_text = parallel_text
            && remaining > 1
            && (!parquet || remaining >= 3)
            && memory.saturating_sub(allocation.memory)
                >= crate::read::text_parallel::TEXT_MEMORY_BYTES;
        if parquet {
            allocation.parquet_jobs = if parallel_text {
                (remaining / 2).min(remaining - 2)
            } else {
                remaining
            }
            .min(super::MAX_PARQUET_ENCODE_JOBS);
            allocation.cpu += allocation.parquet_jobs;
        }
        if parallel_text {
            allocation.text_jobs = cpu - allocation.cpu;
            allocation.cpu += allocation.text_jobs;
            allocation.memory += crate::read::text_parallel::TEXT_MEMORY_BYTES;
        } else if matches!(
            to,
            OutputFormat::Csv | OutputFormat::Tsv | OutputFormat::Psv
        ) && !is_small(input)
            && cpu > allocation.cpu
            && memory.saturating_sub(allocation.memory) >= FORMAT_MEMORY_BYTES
        {
            allocation.format_jobs = (cpu - allocation.cpu).min(MAX_FORMAT_JOBS);
            allocation.cpu += allocation.format_jobs;
            allocation.memory += FORMAT_MEMORY_BYTES;
        }
        allocation
    }
}

pub(crate) fn largest_decode<'a>(inputs: &[&'a Path], to: OutputFormat) -> Option<&'a Path> {
    inputs
        .iter()
        .copied()
        .max_by_key(|input| image_decode_bytes(input, to))
}

pub(crate) fn image_decode_bytes(input: &Path, to: OutputFormat) -> usize {
    InputFormat::from_path(input)
        .is_ok_and(|format| format.family() == Family::Image)
        .then(|| crate::image::header_size(input).ok())
        .flatten()
        .map_or(0, |header| {
            let bytes = match to {
                OutputFormat::Webp => header.estimated_webp_encode_bytes(),
                OutputFormat::Png => header.estimated_png_encode_bytes(),
                OutputFormat::Bmp => header.estimated_bmp_encode_bytes(),
                OutputFormat::Tiff => header.estimated_tiff_encode_bytes(),
                _ => header.estimated_decode_bytes(),
            };
            usize::try_from(bytes).unwrap_or(usize::MAX)
        })
}

pub fn map_conversions<T: Sync, R: Send>(
    items: &[T],
    jobs: usize,
    work: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    process_resources().map(items, jobs, work)
}

#[cfg(test)]
mod tests;
