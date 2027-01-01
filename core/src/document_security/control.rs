use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::{Duration, Instant};

use super::{SafetyCode, SafetyError};

pub(crate) const RELEASE_WORK_TIMEOUT: Duration = Duration::from_secs(30);
pub(crate) const DEFAULT_WORK_TIMEOUT: Duration = if cfg!(debug_assertions) {
    Duration::from_secs(3600)
} else {
    RELEASE_WORK_TIMEOUT
};

#[derive(Clone, Debug, Default)]
pub(crate) struct CancellationToken(Arc<AtomicBool>);

impl CancellationToken {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct WorkControl {
    cancellation: CancellationToken,
    deadline: Option<Instant>,
}

impl Default for WorkControl {
    fn default() -> Self {
        Self::with_default_deadline(CancellationToken::new())
    }
}

impl WorkControl {
    pub(crate) fn with_default_deadline(cancellation: CancellationToken) -> Self {
        Self::with_timeout(cancellation, DEFAULT_WORK_TIMEOUT)
    }

    pub(crate) fn with_timeout(cancellation: CancellationToken, timeout: Duration) -> Self {
        let now = Instant::now();
        Self {
            cancellation,
            deadline: now
                .checked_add(timeout)
                .or_else(|| now.checked_add(DEFAULT_WORK_TIMEOUT))
                .or(Some(now)),
        }
    }

    #[cfg(any(test, feature = "fuzzing"))]
    pub(crate) fn new(cancellation: CancellationToken, deadline: Option<Instant>) -> Self {
        Self {
            cancellation,
            deadline,
        }
    }

    #[cfg(any(test, feature = "fuzzing"))]
    pub(crate) fn without_deadline(cancellation: CancellationToken) -> Self {
        Self::new(cancellation, None)
    }

    #[cfg(test)]
    pub(crate) fn cancellation(&self) -> &CancellationToken {
        &self.cancellation
    }

    #[cfg(test)]
    pub(crate) fn deadline(&self) -> Option<Instant> {
        self.deadline
    }

    pub(crate) fn checkpoint(&self) -> Result<(), SafetyError> {
        if self.cancellation.is_cancelled() {
            return Err(SafetyError::new(
                SafetyCode::Cancelled,
                "document-control",
                "operation was cancelled",
            ));
        }

        if self
            .deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            return Err(SafetyError::new(
                SafetyCode::TimedOut,
                "document-control",
                "operation exceeded its deadline",
            ));
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests;
