use indicatif::ProgressBar;
use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use crate::output::{diagnostic, out};

enum Line {
    Out(String),
    Diagnostic(String),
}

#[derive(Default)]
pub(super) struct JobLog(Vec<Line>);

impl JobLog {
    pub(super) fn out(&mut self, line: String) {
        self.0.push(Line::Out(line));
    }

    pub(super) fn diagnostic(&mut self, line: String) {
        self.0.push(Line::Diagnostic(line));
    }

    pub(super) fn diagnostics(&mut self, lines: Vec<String>) {
        self.0.extend(lines.into_iter().map(Line::Diagnostic));
    }
}

struct Pending {
    next: usize,
    waiting: BTreeMap<usize, JobLog>,
}

pub(super) struct OrderedLog<'a> {
    bar: &'a ProgressBar,
    pending: Mutex<Pending>,
}

impl<'a> OrderedLog<'a> {
    pub(super) fn new(bar: &'a ProgressBar) -> Self {
        Self {
            bar,
            pending: Mutex::new(Pending {
                next: 0,
                waiting: BTreeMap::new(),
            }),
        }
    }

    pub(super) fn submit(&self, index: usize, log: JobLog) {
        let mut pending = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
        pending.waiting.insert(index, log);
        let mut ready = Vec::new();
        loop {
            let next = pending.next;
            let Some(log) = pending.waiting.remove(&next) else {
                break;
            };
            ready.push(log);
            pending.next += 1;
        }
        self.write(ready);
    }

    pub(super) fn finish(&self) {
        let mut pending = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
        let ready = std::mem::take(&mut pending.waiting).into_values().collect();
        self.write(ready);
    }

    fn write(&self, logs: Vec<JobLog>) {
        if logs.is_empty() {
            return;
        }
        self.bar.suspend(|| {
            for line in logs.into_iter().flat_map(|log| log.0) {
                match line {
                    Line::Out(text) => out(format_args!("{text}")),
                    Line::Diagnostic(text) => diagnostic(format_args!("{text}")),
                }
            }
        });
    }
}
