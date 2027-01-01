use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

type Outcome<R> = (usize, std::thread::Result<R>);

fn contained<T, R>(work: &(dyn Fn(T) -> R + Send + Sync), item: T) -> std::thread::Result<R> {
    catch_unwind(AssertUnwindSafe(|| {
        let _recovered = crate::panic_scope::enter();
        work(item)
    }))
}

pub(crate) struct DecodeAhead<T, R> {
    work: Arc<dyn Fn(T) -> R + Send + Sync>,
    jobs: Option<Sender<(usize, T)>>,
    outcomes: Receiver<Outcome<R>>,
    workers: Vec<JoinHandle<()>>,
    finished: HashMap<usize, std::thread::Result<R>>,
    sent: usize,
    next: usize,
}

impl<T: Send + 'static, R: Send + 'static> DecodeAhead<T, R> {
    pub(crate) fn new(workers: usize, work: impl Fn(T) -> R + Send + Sync + 'static) -> Self {
        let work: Arc<dyn Fn(T) -> R + Send + Sync> = Arc::new(work);
        let (jobs, queue) = channel::<(usize, T)>();
        let queue = Arc::new(Mutex::new(queue));
        let (done, outcomes) = channel();
        let workers = (0..workers)
            .map_while(|_| {
                let (work, queue, done) = (work.clone(), queue.clone(), done.clone());
                std::thread::Builder::new()
                    .spawn(move || loop {
                        let job = queue.lock().unwrap_or_else(PoisonError::into_inner).recv();
                        let Ok((index, item)) = job else {
                            break;
                        };
                        let outcome = contained(&*work, item);
                        if done.send((index, outcome)).is_err() {
                            break;
                        }
                    })
                    .ok()
            })
            .collect();
        Self {
            work,
            jobs: Some(jobs),
            outcomes,
            workers,
            finished: HashMap::new(),
            sent: 0,
            next: 0,
        }
    }

    pub(crate) fn has_room(&self) -> bool {
        self.sent - self.next <= self.workers.len()
    }

    pub(crate) fn send(&mut self, item: T) {
        let index = self.sent;
        self.sent += 1;
        match &self.jobs {
            Some(jobs) if !self.workers.is_empty() => {
                let _ = jobs.send((index, item));
            }
            _ => {
                self.finished.insert(index, contained(&*self.work, item));
            }
        }
    }

    pub(crate) fn wait(&mut self) -> Option<std::thread::Result<R>> {
        loop {
            if let Some(outcome) = self.finished.remove(&self.next) {
                self.next += 1;
                return Some(outcome);
            }
            if self.sent == self.next {
                return None;
            }
            let (index, outcome) = self
                .outcomes
                .recv()
                .expect("decoding workers outlive their jobs");
            self.finished.insert(index, outcome);
        }
    }
}

impl<T, R> Drop for DecodeAhead<T, R> {
    fn drop(&mut self) {
        self.jobs.take();
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}
