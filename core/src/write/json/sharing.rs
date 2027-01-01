use arrow::array::RecordBatch;
use std::collections::VecDeque;
use std::io::Write;
use std::ops::Range;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Mutex, PoisonError};

use super::rows::{Rows, Target, Text};
use crate::convert::admission::MIB;
use crate::convert::resources::{self, process_resources};
use crate::IqlebError;

pub(super) const TEXT_BYTES: usize = 60 * 1024;
const MAX_KEPT_BYTES: usize = 4 * TEXT_BYTES;
const MAX_HELD_BYTES: usize = MIB;
const MAX_JOBS: usize = 4;
pub(super) const SHARED_MEMORY_BYTES: usize = 32 * MIB;

pub(super) fn extra_jobs() -> usize {
    resources::current().map_or(0, |grant| {
        let (cpu, memory) = process_resources().limits();
        let usage = process_resources().usage();
        let free = borrowable(
            (cpu, memory),
            (usage.cpu_slots, usage.memory_bytes),
            (grant.cpu, grant.memory),
            (
                cpu / resources::concurrent_files(),
                resources::memory_share(),
            ),
        );
        free.map_or(0, |free| (grant.text_jobs + free).min(MAX_JOBS))
    })
}

pub(super) fn borrowable(
    limits: (usize, usize),
    used: (usize, usize),
    granted: (usize, usize),
    share: (usize, usize),
) -> Option<usize> {
    let granted_here = used.0 >= granted.0 && used.1 >= granted.1;
    let memory = share
        .1
        .saturating_sub(granted.1)
        .min(limits.1.saturating_sub(used.1));
    if !granted_here || memory < SHARED_MEMORY_BYTES {
        return None;
    }
    Some(
        share
            .0
            .saturating_sub(granted.0)
            .min(limits.0.saturating_sub(used.0)),
    )
}

struct Slice {
    batch: RecordBatch,
    rows: Range<usize>,
    written: u64,
    held: usize,
}

struct Task {
    index: usize,
    batch: RecordBatch,
    rows: Range<usize>,
    written: u64,
    buffer: Vec<u8>,
}

enum State {
    Running,
    Failed,
    Ready(Text),
}

struct Writer<'a, W: Write + ?Sized> {
    out: &'a mut W,
    target: Target<'a>,
    progress: &'a mut dyn FnMut(u64),
    tasks: Sender<Task>,
    finished: Receiver<(usize, Option<Text>)>,
    pending: VecDeque<(Slice, State)>,
    first: usize,
    running: usize,
    held: usize,
    stride: usize,
    spare: Vec<Vec<u8>>,
}

pub(super) fn write_batches<W: Write + ?Sized>(
    batches: impl Iterator<Item = Result<RecordBatch, IqlebError>>,
    out: &mut W,
    target: Target<'_>,
    jobs: impl Fn() -> usize,
    progress: &mut dyn FnMut(u64),
) -> Result<u64, IqlebError> {
    let (tasks, queue) = channel();
    let queue = &Mutex::new(queue);
    let (done, finished) = channel();
    std::thread::scope(move |scope| {
        let mut writer = Writer {
            out,
            target,
            progress,
            tasks,
            finished,
            pending: VecDeque::new(),
            first: 0,
            running: 0,
            held: 0,
            stride: 0,
            spare: Vec::new(),
        };
        let mut threads = 0;
        let mut written = 0;
        for batch in batches {
            let batch = match batch {
                Ok(batch) => batch,
                Err(error) => {
                    writer.drain()?;
                    return Err(error);
                }
            };
            let mut jobs = jobs();
            while threads < jobs {
                let done = done.clone();
                let run = move || format_tasks(queue, &done, target);
                if std::thread::Builder::new()
                    .spawn_scoped(scope, run)
                    .is_err()
                {
                    jobs = threads;
                    break;
                }
                threads += 1;
            }
            writer.write(&batch, written, jobs)?;
            written += batch.num_rows() as u64;
        }
        writer.drain()?;
        Ok(written)
    })
}

fn format_tasks(
    queue: &Mutex<Receiver<Task>>,
    done: &Sender<(usize, Option<Text>)>,
    target: Target<'_>,
) {
    loop {
        let task = queue.lock().unwrap_or_else(PoisonError::into_inner).recv();
        let Ok(task) = task else {
            return;
        };
        let index = task.index;
        let text = catch_unwind(AssertUnwindSafe(|| {
            let _recovered = crate::panic_scope::enter();
            format_slice(&task.batch, task.rows, task.written, target, task.buffer)
        }));
        if done.send((index, text.ok())).is_err() {
            return;
        }
    }
}

fn format_slice(
    batch: &RecordBatch,
    range: Range<usize>,
    written: u64,
    target: Target<'_>,
    buffer: Vec<u8>,
) -> Text {
    let rows = Rows::new(batch, range.clone(), target, written);
    let enough = if rows.can_be_shared() {
        2 * TEXT_BYTES
    } else {
        0
    };
    rows.format(range, enough, buffer)
}

impl<W: Write + ?Sized> Writer<'_, W> {
    fn write(&mut self, batch: &RecordBatch, written: u64, jobs: usize) -> Result<(), IqlebError> {
        let total = batch.num_rows();
        let mut start = 0;
        if jobs == 0 || self.stride == 0 {
            self.drain()?;
            let enough = if jobs == 0 { usize::MAX } else { TEXT_BYTES };
            start = self.write_alone(batch, 0..total, written, enough)?;
        }
        while start < total {
            let end = total.min(start + self.stride);
            let mut slice = Slice {
                batch: batch.clone(),
                rows: start..end,
                written,
                held: 0,
            };
            if end == total {
                slice.held = batch.get_array_memory_size();
                self.held += slice.held;
            }
            self.shrink(3 * jobs + 1)?;
            self.push(slice, jobs);
            start = end;
        }
        while self.held > MAX_HELD_BYTES {
            self.shrink(self.pending.len() - 1)?;
        }
        Ok(())
    }

    fn push(&mut self, slice: Slice, jobs: usize) {
        let buffer = self.spare.pop().unwrap_or_default();
        let (batch, rows) = (&slice.batch, slice.rows.clone());
        let state = if self.running <= 2 * jobs {
            self.running += 1;
            let task = Task {
                index: self.first + self.pending.len(),
                batch: batch.clone(),
                rows,
                written: slice.written,
                buffer,
            };
            let _ = self.tasks.send(task);
            State::Running
        } else {
            State::Ready(format_slice(
                batch,
                rows,
                slice.written,
                self.target,
                buffer,
            ))
        };
        self.pending.push_back((slice, state));
    }

    fn drain(&mut self) -> Result<(), IqlebError> {
        self.shrink(0)
    }

    fn shrink(&mut self, most: usize) -> Result<(), IqlebError> {
        while let Ok(message) = self.finished.try_recv() {
            self.settle(message);
        }
        loop {
            while !matches!(self.pending.front(), None | Some((_, State::Running))) {
                self.write_first()?;
            }
            if self.pending.len() <= most {
                return Ok(());
            }
            if let Ok(message) = self.finished.recv() {
                self.settle(message);
            }
        }
    }

    fn settle(&mut self, (index, text): (usize, Option<Text>)) {
        self.running -= 1;
        self.pending[index - self.first].1 = text.map_or(State::Failed, State::Ready);
    }

    fn write_first(&mut self) -> Result<(), IqlebError> {
        let Some((slice, state)) = self.pending.pop_front() else {
            return Ok(());
        };
        self.first += 1;
        self.held -= slice.held;
        let text = match state {
            State::Ready(text) => text,
            _ => format_slice(
                &slice.batch,
                slice.rows.clone(),
                slice.written,
                self.target,
                Vec::new(),
            ),
        };
        let next = self.emit(slice.rows.start, text)?;
        self.write_alone(
            &slice.batch,
            next..slice.rows.end,
            slice.written,
            usize::MAX,
        )?;
        Ok(())
    }

    fn write_alone(
        &mut self,
        batch: &RecordBatch,
        mut range: Range<usize>,
        written: u64,
        enough: usize,
    ) -> Result<usize, IqlebError> {
        if range.is_empty() {
            return Ok(range.end);
        }
        let rows = Rows::new(batch, range.clone(), self.target, written);
        let mut bytes = 0;
        while !range.is_empty() && bytes < enough {
            let buffer = self.spare.pop().unwrap_or_default();
            let text = rows.format(range.clone(), TEXT_BYTES, buffer);
            bytes += text.bytes.len();
            range.start = self.emit(range.start, text)?;
        }
        Ok(range.start)
    }

    fn emit(&mut self, start: usize, text: Text) -> Result<usize, IqlebError> {
        self.out
            .write_all(&text.bytes)
            .map_err(|e| IqlebError::write_foreign(self.target.display, e))?;
        if let Some(error) = text.refusal {
            return Err(error);
        }
        let rows = text.next - start;
        if rows > 0 {
            self.stride = (rows * TEXT_BYTES / text.bytes.len()).max(1);
            (self.progress)(rows as u64);
        }
        if text.bytes.capacity() <= MAX_KEPT_BYTES {
            self.spare.push(text.bytes);
        }
        Ok(text.next)
    }
}

pub(super) fn write_pieces<W: Write + ?Sized>(
    batch: &RecordBatch,
    out: &mut W,
    target: Target<'_>,
    written: u64,
) -> Result<(), IqlebError> {
    let rows = Rows::new(batch, 0..batch.num_rows(), target, written);
    let mut buffer = Vec::new();
    for row in 0..batch.num_rows() {
        let text = rows.format(row..row + 1, 1, buffer);
        if let Some(error) = text.refusal {
            return Err(error);
        }
        for piece in rows.pieces(row, &text.bytes) {
            out.write_all(piece)
                .map_err(|e| IqlebError::write_foreign(target.display, e))?;
        }
        buffer = text.bytes;
    }
    Ok(())
}
