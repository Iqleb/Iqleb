use std::sync::{Arc, Condvar, Mutex, OnceLock};

use sysinfo::{CGroupLimits, MemoryRefreshKind, System};

use super::limits::MIN_DECOMPRESSED_BYTES;
use crate::convert::resources::configured_memory;

const MEMORY_BUDGET_DIVISOR: u64 = 4;

pub(crate) fn memory_budget() -> u64 {
    let budget = memory_budget_from(configured_memory(), batch_or_measured_memory_budget);
    crate::address_space::usable_share(1).map_or(budget, |usable| budget.min(usable))
}

fn batch_or_measured_memory_budget() -> Option<u64> {
    match crate::convert::resources::batch_memory() {
        Some(usize::MAX) => None,
        Some(bytes) => Some(bytes as u64),
        None => measured_memory_budget(),
    }
}

pub(super) fn memory_budget_from(
    configured: Option<usize>,
    measured: impl FnOnce() -> Option<u64>,
) -> u64 {
    configured
        .map(|bytes| bytes as u64)
        .or_else(measured)
        .unwrap_or(MIN_DECOMPRESSED_BYTES)
}

pub(crate) fn measured_memory_budget() -> Option<u64> {
    let mut system = System::new();
    system.refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram());
    let cgroup_limits = (system.total_memory() != 0)
        .then(|| system.cgroup_limits())
        .flatten();
    memory_budget_from_readings(
        system.total_memory(),
        system.available_memory(),
        cgroup_limits,
        nested_cgroup_available_memory(),
    )
}

pub(super) fn memory_budget_from_readings(
    total_memory: u64,
    available_memory: u64,
    cgroup: Option<CGroupLimits>,
    nested: Option<u64>,
) -> Option<u64> {
    let host =
        (total_memory != 0).then(|| cgroup_capped_available_memory(available_memory, cgroup));
    let available_memory = match (host, nested) {
        (Some(host), Some(cap)) => host.min(cap),
        (host, cap) => host.or(cap)?,
    };
    Some(memory_budget_from_available_memory(available_memory))
}

#[cfg(target_os = "linux")]
fn nested_cgroup_available_memory() -> Option<u64> {
    super::cgroup::own_available_memory()
}

#[cfg(not(target_os = "linux"))]
fn nested_cgroup_available_memory() -> Option<u64> {
    None
}

pub(crate) fn memory_budget_from_available_memory(available_memory: u64) -> u64 {
    (available_memory / MEMORY_BUDGET_DIVISOR).max(MIN_DECOMPRESSED_BYTES)
}

pub(super) fn cgroup_capped_available_memory(
    available_memory: u64,
    cgroup: Option<CGroupLimits>,
) -> u64 {
    cgroup.map_or(available_memory, |limits| {
        available_memory.min(limits.total_memory.saturating_sub(limits.rss))
    })
}

pub(super) struct LegacyReaderSlot {
    pub(super) occupied: Mutex<bool>,
    pub(super) available: Condvar,
}

impl LegacyReaderSlot {
    pub(super) fn acquire(self: &Arc<Self>) -> LegacyReaderPermit {
        let mut occupied = self.occupied.lock().expect("legacy reader slot poisoned");
        while *occupied {
            occupied = self
                .available
                .wait(occupied)
                .expect("legacy reader slot poisoned");
        }
        *occupied = true;
        LegacyReaderPermit { slot: self.clone() }
    }
}

pub(super) struct LegacyReaderPermit {
    slot: Arc<LegacyReaderSlot>,
}

impl Drop for LegacyReaderPermit {
    fn drop(&mut self) {
        let mut occupied = self
            .slot
            .occupied
            .lock()
            .expect("legacy reader slot poisoned");
        *occupied = false;
        self.slot.available.notify_one();
    }
}

pub(crate) struct LegacyMemoryBudget {
    bytes: u64,
    _permit: LegacyReaderPermit,
}

impl LegacyMemoryBudget {
    pub(crate) fn bytes(&self) -> u64 {
        self.bytes
    }
}

pub(crate) fn acquire_legacy_memory_budget() -> LegacyMemoryBudget {
    static SLOT: OnceLock<Arc<LegacyReaderSlot>> = OnceLock::new();
    let permit = SLOT
        .get_or_init(|| {
            Arc::new(LegacyReaderSlot {
                occupied: Mutex::new(false),
                available: Condvar::new(),
            })
        })
        .acquire();
    LegacyMemoryBudget {
        bytes: memory_budget(),
        _permit: permit,
    }
}
