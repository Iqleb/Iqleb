//! Format matrix definitions and conversion capabilities.

#![forbid(unsafe_code)]

const _: Option<&str> = option_env!("IQLEB_CHECKOUT");

mod addon;
mod archive;
mod audio;
mod digest;
mod family;
mod font;
mod input_files;
mod input_format;
mod matrix;
mod maturity;
mod model;
mod output_format;
mod presentation;
mod subtitle;
mod transport_stream;
mod unsupported;
mod usual;
mod video;

#[cfg(test)]
mod compression_tests;
#[cfg(test)]
mod extension_tests;
#[cfg(test)]
mod family_tests;
#[cfg(test)]
mod format_tests;
#[cfg(test)]
mod matrix_tests;
#[cfg(test)]
mod maturity_tests;
#[cfg(test)]
mod raw_extension_tests;
#[cfg(test)]
mod registry_tests;
#[cfg(test)]
mod shell_extension_tests;
#[cfg(test)]
mod target_tables_tests;
#[cfg(test)]
mod usual_tests;

pub use addon::{
    addon_format, addon_input, addon_route, AddonFormat, AddonRoute, AddonValidator, MissingAddon,
    ADDON_FORMATS, ADDON_ROUTES,
};
pub use archive::{archive_level_range, LevelRange};
pub use audio::{audio_target_keeps, AudioKeeps};
pub use digest::{hex, Sha256};
pub use family::{is_family_bridge, Family, FamilyAvailability, FAMILY_AVAILABILITY};
pub use input_files::{
    Compression, UnsupportedCompressedInput, UnsupportedInput, UnsupportedInputFormat,
    COMPRESSION_EXTENSIONS, DECOMPRESSED_INPUT_EXTENSIONS,
};
pub use input_format::{
    shell_input_extensions, InputFormat, CHOSEN_INPUT_FORMATS, COMPOUND_INPUT_EXTENSIONS,
    INPUT_EXTENSIONS, SHELL_EXCLUDED_EXTENSIONS, UNLISTED_INPUT_EXTENSIONS,
};
pub use matrix::{allowed_outputs, route_maturity, routes, Route};
pub use maturity::{menu_label_for, selection_maturity, Maturity, BETA_MENU_SUFFIX};
pub use model::{model_target_keeps, ModelKeeps};
pub use output_format::OutputFormat;
pub use subtitle::{caption_target_drops, CAPTION_CONSTRUCTS};
pub use transport_stream::{transport_stream_layout, TRANSPORT_STREAM_PROBE_BYTES};
pub use unsupported::{known_unsupported, KnownUnsupported, UnsupportedReason, KNOWN_UNSUPPORTED};
pub use usual::usual_target;
