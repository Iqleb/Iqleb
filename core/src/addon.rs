mod check;
mod convert;
mod kit;
mod layout;
mod m4a;
mod provider;
#[cfg(test)]
mod tests;
mod tiff;

#[cfg(feature = "fuzzing")]
pub(crate) use check::check;
pub use convert::{
    addons_unavailable, check_addon_output, convert_with_addon, inspect_with_addon, resolve_addon,
    AddonInspection, AddonJob,
};
pub use iqleb_addon_runner::remove_live_folders as remove_live_addon_folders;
pub use iqleb_addon_runner::Stream as AddonStream;
pub use iqleb_addons::{
    Enabled as EnabledAddon, Store as AddonStore, StoreError as AddonStoreError,
};
pub use kit::{check_addon, KitCheck, KitResult};
pub use provider::{AddonProgram, Provider};
