//! Resource guards for compressed and archived inputs.

#[cfg(target_os = "linux")]
use super::cgroup;
use super::{decoder_limit, members, transcode};

mod budget;
mod columnar;
mod copied_text;
mod limits;
mod memory;
mod prices;
mod run_end_expansion;
mod trip;
mod view_expansion;
mod zip;

pub(crate) use budget::*;
pub(crate) use columnar::*;
pub(crate) use copied_text::*;
pub(crate) use limits::*;
pub(crate) use memory::*;
pub(crate) use prices::*;
pub(crate) use run_end_expansion::*;
pub(crate) use trip::*;
pub(crate) use view_expansion::*;
pub(crate) use zip::*;

pub fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

pub fn human_bytes_ceil(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    let mut tenths = (value * 10.0).ceil();
    if tenths >= 10240.0 && unit < UNITS.len() - 1 {
        tenths = 10.0;
        unit += 1;
    }
    format!("{:.1} {}", tenths / 10.0, UNITS[unit])
}

#[cfg(test)]
mod rounding_up;

#[cfg(test)]
mod copied_text_tests;

#[cfg(test)]
mod charge_extend_tests;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod truncated_directory;

#[cfg(test)]
mod reader_entries;

#[cfg(test)]
mod declared_size;

#[cfg(test)]
mod budget_limits;
#[cfg(test)]
pub(super) mod budget_order;

#[cfg(test)]
mod budget_helpers;

#[cfg(test)]
mod budget_property;

#[cfg(test)]
mod budget_source;

#[cfg(test)]
mod legacy_budget_slot;

#[cfg(test)]
mod ceiling_tests;

#[cfg(test)]
mod columnar_tests;

#[cfg(test)]
mod run_end_expansion_tests;

#[cfg(test)]
mod view_expansion_tests;
