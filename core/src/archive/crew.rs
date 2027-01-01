use std::collections::VecDeque;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{Builder, JoinHandle};

use crate::cancel::ConversionCancellation;

#[derive(Clone, Default)]
pub(super) struct Halt {
    cancellation: ConversionCancellation,
    dropped: Arc<AtomicBool>,
}

impl Halt {
    pub(super) fn check(&self) -> io::Result<()> {
        if self.cancellation.is_cancelled() || self.dropped.load(Ordering::Relaxed) {
            return Err(io::Error::other("the packing was stopped"));
        }
        Ok(())
    }
}

struct Signal(Sender<()>);

impl Drop for Signal {
    fn drop(&mut self) {
        let _ = self.0.send(());
    }
}

pub(super) struct Crew<R> {
    jobs: usize,
    halt: Halt,
    queue: VecDeque<JoinHandle<io::Result<R>>>,
    running: usize,
    signal: Sender<()>,
    done: Receiver<()>,
}

fn taken<B>(slot: &Mutex<Option<B>>) -> io::Result<B> {
    slot.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
        .ok_or_else(|| io::Error::other("a block was taken twice"))
}

impl<R> Default for Crew<R> {
    fn default() -> Self {
        let (signal, done) = channel();
        Self {
            jobs: 1,
            halt: Halt::default(),
            queue: VecDeque::new(),
            running: 0,
            signal,
            done,
        }
    }
}

impl<R: Send + 'static> Crew<R> {
    pub(super) fn allot(&mut self, jobs: usize, cancellation: &ConversionCancellation) {
        self.jobs = jobs.max(1);
        self.halt.cancellation = cancellation.clone();
        while self.running > self.jobs && self.done.recv().is_ok() {
            self.running -= 1;
        }
    }

    pub(super) fn jobs(&self) -> usize {
        self.jobs
    }

    pub(super) fn halt(&self) -> &Halt {
        &self.halt
    }

    fn emit_front(&mut self, emit: &mut dyn FnMut(R) -> io::Result<()>) -> io::Result<()> {
        let Some(front) = self.queue.pop_front() else {
            return Ok(());
        };
        let packed = front
            .join()
            .unwrap_or_else(|_| Err(io::Error::other("a packing thread panicked")))?;
        emit(packed)
    }

    pub(super) fn drain(&mut self, emit: &mut dyn FnMut(R) -> io::Result<()>) -> io::Result<()> {
        self.trim(0, emit)
    }

    pub(super) fn trim(
        &mut self,
        keep: usize,
        emit: &mut dyn FnMut(R) -> io::Result<()>,
    ) -> io::Result<()> {
        while self.queue.len() > keep {
            self.emit_front(emit)?;
        }
        Ok(())
    }

    pub(super) fn push<B: Send + 'static>(
        &mut self,
        block: B,
        pack: impl Fn(B, &Halt) -> io::Result<R> + Send + Copy + 'static,
        emit: &mut dyn FnMut(R) -> io::Result<()>,
    ) -> io::Result<()> {
        loop {
            self.running -= self.done.try_iter().count();
            let full = self.queue.len() >= 2 * self.jobs;
            if full || self.queue.front().is_some_and(JoinHandle::is_finished) {
                self.emit_front(emit)?;
            } else if self.running < self.jobs {
                break;
            } else if self.done.recv().is_ok() {
                self.running -= 1;
            }
        }
        let slot = Arc::new(Mutex::new(Some(block)));
        let (shared, halt, signal) = (slot.clone(), self.halt.clone(), self.signal.clone());
        let spawned = Builder::new().spawn(move || {
            let _signal = Signal(signal);
            pack(taken(&shared)?, &halt)
        });
        match spawned {
            Ok(worker) => {
                self.running += 1;
                self.queue.push_back(worker);
                Ok(())
            }
            Err(_) => {
                self.drain(emit)?;
                emit(pack(taken(&slot)?, &self.halt)?)
            }
        }
    }
}

impl<R> Drop for Crew<R> {
    fn drop(&mut self) {
        self.halt.dropped.store(true, Ordering::Relaxed);
        for worker in self.queue.drain(..) {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests;
