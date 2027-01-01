#![forbid(unsafe_code)]

mod files;
mod json;
mod lock_file;
mod manifest;
mod store;
mod text;

pub use json::Json;
pub use manifest::{
    current_platform, Manifest, ManifestError, ManifestRoute, Program, MAX_MANIFEST_BYTES,
    PLATFORMS,
};
pub use store::{default_root, open_folder, Enabled, Refusal, Sheet, Status, Store, StoreError};
pub use text::{clean, escape};
