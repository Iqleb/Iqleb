use std::io::Read;
use std::mem::size_of;
use std::ops::{Deref, DerefMut};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use crate::convert::admission::{address_space_refusal, too_large};
use crate::convert::resources::{address_space_binds_share, memory_share};
use crate::IqlebError;

pub(super) struct Shared {
    path: Box<Path>,
    limit: u64,
    address_space_files: Option<u64>,
    used: AtomicU64,
}

#[derive(Clone)]
pub(crate) struct Budget {
    pub(super) shared: Arc<Shared>,
}

#[must_use = "dropping a Charge releases it"]
pub(crate) struct Charge {
    budget: Budget,
    bytes: u64,
}

#[must_use = "dropping a Charged value releases its charge"]
pub(crate) struct Charged<T> {
    value: T,
    charge: Charge,
}

impl Budget {
    pub(crate) fn new(path: &Path, limit: u64) -> Self {
        Self::bounded(path, limit, None)
    }

    fn bounded(path: &Path, limit: u64, address_space_files: Option<u64>) -> Self {
        Self {
            shared: Arc::new(Shared {
                path: path.into(),
                limit,
                address_space_files,
                used: AtomicU64::new(0),
            }),
        }
    }

    pub(crate) fn for_conversion(path: &Path) -> Self {
        Self::bounded(
            path,
            u64::try_from(memory_share()).unwrap_or(u64::MAX),
            address_space_binds_share().map(|files| files as u64),
        )
    }

    pub(crate) fn path(&self) -> &Path {
        &self.shared.path
    }

    pub(crate) fn limit(&self) -> u64 {
        self.shared.limit
    }

    pub(crate) fn used(&self) -> u64 {
        self.shared.used.load(Ordering::SeqCst)
    }

    pub(crate) fn reserve(&self, stage: &str, bytes: u64) -> Result<Charge, IqlebError> {
        self.keep(stage, bytes)?;
        Ok(Charge {
            budget: self.clone(),
            bytes,
        })
    }

    pub(crate) fn keep(&self, stage: &str, bytes: u64) -> Result<(), IqlebError> {
        let shared = &self.shared;
        let mut used = shared.used.load(Ordering::SeqCst);
        loop {
            let total = match used.checked_add(bytes) {
                Some(total) if total <= shared.limit => total,
                _ => return Err(self.refusal(stage, used.saturating_add(bytes))),
            };
            match shared
                .used
                .compare_exchange_weak(used, total, Ordering::SeqCst, Ordering::SeqCst)
            {
                Ok(_) => return Ok(()),
                Err(current) => used = current,
            }
        }
    }

    pub(crate) fn remaining(&self) -> u64 {
        self.shared.limit.saturating_sub(self.used())
    }

    pub(crate) fn shortfall(&self, bytes: u64) -> Option<(u64, u64)> {
        let used = self.used();
        match used.checked_add(bytes) {
            Some(total) if total <= self.shared.limit => None,
            _ => Some((used.saturating_add(bytes), self.shared.limit)),
        }
    }

    fn release(&self, bytes: u64) {
        #[allow(deprecated)]
        let _ = self
            .shared
            .used
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |used| {
                Some(used.saturating_sub(bytes))
            });
    }

    pub(crate) fn refusal(&self, stage: &str, total: u64) -> IqlebError {
        if let Some(files) = self.shared.address_space_files {
            return address_space_refusal(
                &self.shared.path,
                stage,
                total,
                self.shared.limit,
                files,
            );
        }
        too_large(
            &self.shared.path,
            stage,
            usize::try_from(total).unwrap_or(usize::MAX),
            usize::try_from(self.shared.limit).unwrap_or(usize::MAX),
        )
    }

    fn overflow(&self, stage: &str) -> IqlebError {
        self.refusal(stage, u64::MAX)
    }

    fn bytes_of(&self, stage: &str, count: u64, unit_bytes: u64) -> Result<u64, IqlebError> {
        count
            .checked_mul(unit_bytes)
            .ok_or_else(|| self.overflow(stage))
    }

    fn allocate<T>(
        &self,
        stage: &str,
        count: u64,
        bytes: u64,
    ) -> Result<Charged<Vec<T>>, IqlebError> {
        let charge = self.reserve(stage, bytes)?;
        let mut value = Vec::new();
        usize::try_from(count)
            .ok()
            .and_then(|count| value.try_reserve_exact(count).ok())
            .ok_or_else(|| self.refusal(stage, bytes))?;
        Ok(Charged { value, charge })
    }
}

impl Charge {
    #[cfg(test)]
    pub(crate) fn bytes(&self) -> u64 {
        self.bytes
    }

    pub(crate) fn extend(&mut self, stage: &str, bytes: u64) -> Result<(), IqlebError> {
        self.budget.keep(stage, bytes)?;
        self.bytes += bytes;
        Ok(())
    }

    pub(crate) fn keep_charged_for_the_whole_conversion(mut self) {
        self.bytes = 0;
    }
}

impl Drop for Charge {
    fn drop(&mut self) {
        self.budget.release(self.bytes);
    }
}

impl<T> Charged<T> {
    #[cfg(test)]
    pub(crate) fn charge(&self) -> &Charge {
        &self.charge
    }

    pub(crate) fn keep_charged_for_the_whole_conversion(self) -> T {
        let Self { value, mut charge } = self;
        charge.bytes = 0;
        value
    }
}

impl<T> Deref for Charged<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.value
    }
}

impl<T> DerefMut for Charged<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.value
    }
}

pub(crate) fn charged_vec<T>(
    budget: &Budget,
    stage: &str,
    count: u64,
) -> Result<Charged<Vec<T>>, IqlebError> {
    let bytes = budget.bytes_of(stage, count, size_of::<T>() as u64)?;
    budget.allocate(stage, count, bytes)
}

pub(crate) fn charged_repeat(
    budget: &Budget,
    stage: &str,
    unit_bytes: u64,
    count: u64,
) -> Result<Charge, IqlebError> {
    let bytes = budget.bytes_of(stage, count, unit_bytes)?;
    budget.reserve(stage, bytes)
}

pub(crate) fn charged_read_exact(
    reader: &mut impl Read,
    budget: &Budget,
    stage: &str,
    count: u64,
) -> Result<Charged<Vec<u8>>, IqlebError> {
    let mut buffer = budget.allocate::<u8>(stage, count, count)?;
    let outcome = reader
        .take(count)
        .read_to_end(&mut buffer)
        .and_then(|read| {
            if read as u64 == count {
                Ok(())
            } else {
                Err(std::io::ErrorKind::UnexpectedEof.into())
            }
        });
    match outcome {
        Ok(()) => Ok(buffer),
        Err(source) => Err(IqlebError::Io {
            path: budget.shared.path.display().to_string(),
            source,
        }),
    }
}
