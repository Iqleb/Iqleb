mod claimed;
mod create;
mod gate;
mod held;
mod permissions;
mod recreate;
mod registry;
mod staged;

pub use claimed::ClaimedFile;
pub(crate) use create::create_owner_only;
pub use create::remove_if_abandoned;
pub use gate::{lock_pending, SweepGate};
pub use recreate::{allow_recreate, create_dir_usable, recreatable};
pub use registry::remove_live_claims;
pub use staged::create_staged;
pub(crate) use staged::{open_for_write, staged_temp, StagedTemp};

#[cfg(all(test, windows))]
use claimed::replace_existing;
#[cfg(test)]
use claimed::{inspect_backup, move_noreplace, publish_attempt, reserve_backup, BackupState};
#[cfg(all(test, unix))]
use permissions::{creation_mode, default_mode, probe_mode, CreationModes, CACHED_FOLDERS};
#[cfg(test)]
use recreate::open_recreating;
#[cfg(all(test, unix))]
use registry::{sweep, Registry, PROBE_SWEEP_WAIT};

#[cfg(all(test, unix))]
mod mode_tests;

#[cfg(all(test, unix))]
mod probe_tests;

#[cfg(test)]
mod move_tests;

#[cfg(test)]
mod held_tests;

#[cfg(test)]
mod retry_tests;

#[cfg(test)]
mod unhold_tests;
