use orc_rust::reader::ChunkReader;
use orc_rust::stripe::StripeMetadata;
use std::path::Path;
#[cfg(test)]
use std::{collections::BTreeMap, path::PathBuf, sync::Mutex};

use super::chunks::{GuardedFile, MAX_ORC_CHUNK_BYTES};
use super::compression::decompress_footer;
use super::list_elements::stripe_footer;
use crate::convert::admission::{over_budget, too_large};
use crate::convert::resources::process_resources;
use crate::read::guard::{Budget, Charge};
use crate::IqlebError;

pub(super) const MAX_STRIPE_STREAM_BYTES: u64 = 512 * 1024 * 1024;
const STRIPE_COPIES: u64 = 3;
pub(super) const SCAN_COPIES: u64 = 3;

#[cfg(test)]
pub(super) static STREAM_STEPS: Mutex<BTreeMap<PathBuf, usize>> = Mutex::new(BTreeMap::new());
pub(super) const TYPE_BYTES: u64 = 1024;
pub(super) const LIST_ELEMENT_BYTES: u64 = 16;

pub(super) struct StripeLimits {
    pub(super) budget: Budget,
    pub(super) ceiling: u64,
    pub(super) chunk: u64,
    pub(super) process_memory: u64,
}

impl StripeLimits {
    pub(super) fn standard(path: &Path) -> Self {
        Self {
            budget: Budget::for_conversion(path),
            ceiling: MAX_STRIPE_STREAM_BYTES,
            chunk: MAX_ORC_CHUNK_BYTES,
            process_memory: process_resources().limits().1 as u64,
        }
    }
}

pub(super) fn admit(
    reader: &mut GuardedFile,
    path: &Path,
    info: &StripeMetadata,
    compression: u64,
    limits: &StripeLimits,
) -> Result<Option<Charge>, IqlebError> {
    let declared = info.index_length() + info.data_length();
    let end = info.offset() + declared;
    if declared > limits.ceiling {
        return if streams_add_up(reader, path, info, compression, declared, limits)? {
            Err(too_large(
                path,
                "ORC stripe streams",
                size(declared),
                size(limits.ceiling),
            ))
        } else {
            Ok(None)
        };
    }
    reader.streams = info.offset()..end;
    let held = declared * STRIPE_COPIES;
    reserve(
        path,
        &limits.budget,
        "ORC stripe",
        held,
        limits.process_memory,
    )
    .map(Some)
}

fn reserve(
    path: &Path,
    budget: &Budget,
    stage: &str,
    held: u64,
    process_memory: u64,
) -> Result<Charge, IqlebError> {
    let advised = u128::from(held) * u128::from(process_memory) / u128::from(budget.limit());
    budget.reserve(stage, held).map_err(|_| {
        over_budget(
            path,
            stage,
            size(held),
            size(budget.limit()),
            usize::try_from(advised).unwrap_or(usize::MAX),
        )
    })
}

pub(super) fn admit_types(path: &Path, budget: &Budget, types: u64) -> Result<Charge, IqlebError> {
    let held = types.saturating_mul(TYPE_BYTES);
    let process_memory = process_resources().limits().1 as u64;
    reserve(path, budget, "ORC type list", held, process_memory)
}

pub(super) fn admit_lists(
    path: &Path,
    budget: &Budget,
    elements: u64,
    process_memory: u64,
) -> Result<Charge, IqlebError> {
    admit_scan(
        path,
        budget,
        elements.saturating_mul(LIST_ELEMENT_BYTES),
        process_memory,
    )
}

pub(super) fn admit_scan(
    path: &Path,
    budget: &Budget,
    held: u64,
    process_memory: u64,
) -> Result<Charge, IqlebError> {
    reserve(path, budget, "ORC list elements", held, process_memory)
}

fn size(bytes: u64) -> usize {
    usize::try_from(bytes).unwrap_or(usize::MAX)
}

fn streams_add_up(
    reader: &GuardedFile,
    path: &Path,
    info: &StripeMetadata,
    compression: u64,
    declared: u64,
    limits: &StripeLimits,
) -> Result<bool, IqlebError> {
    Ok(
        stripe_footer(reader, path, info, compression, limits)?.is_some_and(|(footer, _)| {
            footer
                .streams
                .iter()
                .try_fold(0u64, |sum, stream| sum.checked_add(stream.length()))
                == Some(declared)
        }),
    )
}

pub(super) fn read_stream(
    reader: &GuardedFile,
    path: &Path,
    compression: u64,
    ceiling: u64,
    limits: &StripeLimits,
    (offset, length): (u64, u64),
) -> Result<Option<(Vec<u8>, Charge)>, IqlebError> {
    let _held_raw = admit_scan(path, &limits.budget, length, limits.process_memory)?;
    let Ok(raw) = reader.get_bytes(offset, length) else {
        return Ok(None);
    };
    decompress_charged(path, &raw, compression, ceiling, limits)
}

pub(super) fn decompress_charged(
    path: &Path,
    raw: &[u8],
    compression: u64,
    ceiling: u64,
    limits: &StripeLimits,
) -> Result<Option<(Vec<u8>, Charge)>, IqlebError> {
    let budget = &limits.budget;
    let room = budget.limit().saturating_sub(budget.used()) / SCAN_COPIES;
    let Ok(plain) = decompress_footer(path, raw, compression, ceiling.min(room)) else {
        if room < ceiling {
            drop(admit_scan(
                path,
                budget,
                room.saturating_add(1).saturating_mul(SCAN_COPIES),
                limits.process_memory,
            )?);
        }
        return Ok(None);
    };
    #[cfg(test)]
    if let Some(steps) = STREAM_STEPS.lock().unwrap().get_mut(budget.path()) {
        *steps += plain.len();
    }
    let held = admit_scan(
        path,
        budget,
        (plain.len() as u64).saturating_mul(SCAN_COPIES),
        limits.process_memory,
    )?;
    Ok(Some((plain, held)))
}
