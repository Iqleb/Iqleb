use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const THROTTLE: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Copy)]
pub struct Progress {
    pub rows: u64,
    pub bytes_read: Option<u64>,
    pub total_bytes: u64,
    pub total_rows: Option<u64>,
}

impl Progress {
    pub fn pages(written: u64, total: u64) -> Self {
        Progress {
            rows: written,
            bytes_read: None,
            total_bytes: 0,
            total_rows: Some(total),
        }
    }

    pub fn page_counts(&self) -> Option<(u64, u64)> {
        match (self.bytes_read, self.total_bytes, self.total_rows) {
            (None, 0, Some(total)) => Some((self.rows, total)),
            _ => None,
        }
    }

    pub fn fraction(&self) -> Option<f64> {
        if let Some(bytes) = self.bytes_read {
            if self.total_bytes > 0 {
                return Some((bytes as f64 / self.total_bytes as f64).min(1.0));
            }
        }
        if let Some(total) = self.total_rows {
            if total > 0 {
                return Some((self.rows as f64 / total as f64).min(1.0));
            }
        }
        None
    }
}

pub(crate) struct DiscoveryProgress<F: FnMut(Progress)> {
    callback: F,
    total_bytes: u64,
    last_report: Instant,
}

impl<F: FnMut(Progress)> DiscoveryProgress<F> {
    pub fn new(callback: F, total_bytes: u64) -> Self {
        Self {
            callback,
            total_bytes,
            last_report: Instant::now()
                .checked_sub(THROTTLE)
                .unwrap_or_else(Instant::now),
        }
    }

    pub fn report(&mut self, bytes_read: u64) {
        if self.last_report.elapsed() >= THROTTLE {
            (self.callback)(Progress {
                rows: 0,
                bytes_read: Some(bytes_read),
                total_bytes: self.total_bytes,
                total_rows: None,
            });
            self.last_report = Instant::now();
        }
    }
}

pub(crate) struct ProgressThrottle<F: FnMut(Progress)> {
    callback: F,
    rows: u64,
    bytes_read: Option<Arc<AtomicU64>>,
    /// Bytes a schema-discovery scan already read before decoding started. Counted into every
    /// snapshot so a two-pass conversion's progress moves forward once rather than twice.
    scanned: u64,
    total_bytes: u64,
    total_rows: Option<u64>,
    last_report: Instant,
}

impl<F: FnMut(Progress)> ProgressThrottle<F> {
    pub fn new(
        callback: F,
        bytes_read: Option<Arc<AtomicU64>>,
        total_bytes: u64,
        total_rows: Option<u64>,
    ) -> Self {
        Self {
            callback,
            rows: 0,
            bytes_read,
            scanned: 0,
            total_bytes,
            total_rows,
            last_report: Instant::now(),
        }
    }

    pub fn after_scan(mut self, bytes: u64) -> Self {
        self.scanned = bytes;
        self
    }

    fn snapshot(&self) -> Progress {
        Progress {
            rows: self.rows,
            bytes_read: self
                .bytes_read
                .as_ref()
                .map(|count| self.scanned + count.load(Ordering::Relaxed)),
            total_bytes: self.total_bytes,
            total_rows: self.total_rows,
        }
    }

    pub fn add(&mut self, rows: u64) {
        self.rows += rows;
        if self.last_report.elapsed() >= THROTTLE {
            let snapshot = self.snapshot();
            (self.callback)(snapshot);
            self.last_report = Instant::now();
        }
    }

    pub fn finish(&mut self) -> u64 {
        let snapshot = self.snapshot();
        (self.callback)(snapshot);
        self.rows
    }
}

#[cfg(test)]
mod tests;
