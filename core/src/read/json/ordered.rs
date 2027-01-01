use std::any::Any;
use std::collections::HashMap;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::path::Path;
use std::sync::{mpsc, Arc, Condvar, Mutex, PoisonError};
use std::thread::JoinHandle;

use crate::convert::admission::MIB;

const IN_FLIGHT_BYTES: usize = 64 * MIB;
const SPARE_BLOCKS: usize = 2;
const MAX_WORKERS: usize = 16;

pub(crate) const SCHEMA_BLOCK_BYTES: usize = MIB;

pub(crate) fn schema_workers_for(path: &Path) -> usize {
    if std::fs::metadata(path).map_or(0, |file| file.len()) < SCHEMA_BLOCK_BYTES as u64 {
        return 1;
    }
    crate::convert::resources::current()
        .map_or_else(available, |grant| grant.cpu)
        .clamp(1, MAX_WORKERS)
}

pub(crate) fn decode_workers() -> usize {
    crate::convert::resources::current()
        .map_or_else(
            || crate::convert::text_parquet_jobs(available()).0,
            |grant| grant.cpu.saturating_sub(grant.parquet_jobs),
        )
        .clamp(1, MAX_WORKERS)
}

fn available() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get())
}

type Finished<R> = Result<R, Box<dyn Any + Send>>;
type Produce<B> = Box<dyn FnMut() -> Option<(B, usize)> + Send>;
type Work<B, R> = Box<dyn Fn(B) -> R + Send + Sync>;

struct Source<B> {
    produce: Option<Produce<B>>,
    next: usize,
}

#[derive(Default)]
struct Held {
    blocks: usize,
    bytes: usize,
    cancelled: bool,
}

struct Shared<B, R> {
    source: Mutex<Source<B>>,
    work: Work<B, R>,
    held: Mutex<Held>,
    changed: Condvar,
    blocks: usize,
}

struct Done<R> {
    index: usize,
    bytes: usize,
    result: Finished<R>,
}

impl<B, R> Shared<B, R> {
    fn admit(&self, bytes: usize) -> bool {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        while !held.cancelled
            && held.blocks > 0
            && (held.blocks >= self.blocks || held.bytes.saturating_add(bytes) > IN_FLIGHT_BYTES)
        {
            held = self
                .changed
                .wait(held)
                .unwrap_or_else(PoisonError::into_inner);
        }
        held.blocks += 1;
        held.bytes = held.bytes.saturating_add(bytes);
        !held.cancelled
    }

    fn release(&self, bytes: usize) {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.blocks -= 1;
        held.bytes -= bytes;
        self.changed.notify_all();
    }

    fn cancel(&self) {
        self.held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .cancelled = true;
        self.changed.notify_all();
    }

    fn step(&self) -> Option<Done<R>> {
        let mut source = self.source.lock().unwrap_or_else(PoisonError::into_inner);
        let mut produce = source.produce.take()?;
        let index = source.next;
        source.next += 1;
        let (block, bytes) = match catch_unwind(AssertUnwindSafe(&mut produce)) {
            Ok(produced) => produced?,
            Err(payload) => {
                self.admit(0);
                return Some(Done {
                    index,
                    bytes: 0,
                    result: Err(payload),
                });
            }
        };
        if !self.admit(bytes) {
            return None;
        }
        source.produce = Some(produce);
        drop(source);
        Some(Done {
            index,
            bytes,
            result: catch_unwind(AssertUnwindSafe(|| (self.work)(block))),
        })
    }
}

pub(crate) struct Ordered<B, R> {
    shared: Arc<Shared<B, R>>,
    receiver: Option<mpsc::Receiver<Done<R>>>,
    workers: Vec<JoinHandle<()>>,
    waiting: HashMap<usize, Done<R>>,
    next: usize,
    taken: Option<usize>,
}

impl<B: Send + 'static, R: Send + 'static> Ordered<B, R> {
    pub(crate) fn start(
        workers: usize,
        produce: impl FnMut() -> Option<(B, usize)> + Send + 'static,
        work: impl Fn(B) -> R + Send + Sync + 'static,
    ) -> Self {
        let shared = Arc::new(Shared {
            source: Mutex::new(Source {
                produce: Some(Box::new(produce) as Produce<B>),
                next: 0,
            }),
            work: Box::new(work),
            held: Mutex::default(),
            changed: Condvar::new(),
            blocks: workers + SPARE_BLOCKS,
        });
        let (sender, receiver) = mpsc::channel();
        let threads = if workers > 1 { workers } else { 0 };
        let mut workers = Vec::new();
        for _ in 0..threads {
            let shared = shared.clone();
            let sender = sender.clone();
            let spawned = std::thread::Builder::new().spawn(move || {
                let _recovered = crate::panic_scope::enter();
                while let Some(done) = shared.step() {
                    if sender.send(done).is_err() {
                        break;
                    }
                }
            });
            match spawned {
                Ok(worker) => workers.push(worker),
                Err(_) => break,
            }
        }
        Self {
            shared,
            receiver: (!workers.is_empty()).then_some(receiver),
            workers,
            waiting: HashMap::new(),
            next: 0,
            taken: None,
        }
    }

    fn receive(&mut self) -> Option<Done<R>> {
        let Some(receiver) = &self.receiver else {
            return self.shared.step();
        };
        loop {
            if let Some(done) = self.waiting.remove(&self.next) {
                return Some(done);
            }
            let done = receiver.recv().ok()?;
            self.waiting.insert(done.index, done);
        }
    }
}

impl<B: Send + 'static, R: Send + 'static> Iterator for Ordered<B, R> {
    type Item = R;

    fn next(&mut self) -> Option<R> {
        if let Some(bytes) = self.taken.take() {
            self.shared.release(bytes);
        }
        let done = self.receive()?;
        self.next += 1;
        self.taken = Some(done.bytes);
        match done.result {
            Ok(result) => Some(result),
            Err(payload) => resume_unwind(payload),
        }
    }
}

impl<B, R> Drop for Ordered<B, R> {
    fn drop(&mut self) {
        self.shared.cancel();
        self.receiver.take();
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests;
