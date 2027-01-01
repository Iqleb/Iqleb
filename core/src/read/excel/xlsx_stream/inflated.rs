use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

use super::super::super::dimensions::{all_sheet_parts, resolve_parts, RelatedParts};
use super::super::super::guard::human_bytes;
use crate::IqlebError;

pub(super) type Verified = (PathBuf, u64, Option<SystemTime>, u64);

thread_local! {
    static VERIFIED: Cache = const { Mutex::new(None) };
}

pub(super) type Cache = Mutex<Option<Verified>>;

pub(super) fn check(path: &Path, related: &RelatedParts, ceiling: u64) -> Result<(), IqlebError> {
    VERIFIED.with(|cache| check_cached(cache, path, related, ceiling))
}

pub(super) fn check_cached(
    cache: &Cache,
    path: &Path,
    related: &RelatedParts,
    ceiling: u64,
) -> Result<(), IqlebError> {
    let metadata = std::fs::metadata(path).map_err(|error| IqlebError::io(path, error))?;
    let key = (
        path.to_path_buf(),
        metadata.len(),
        metadata.modified().ok(),
        ceiling,
    );
    if cache
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        == Some(&key)
    {
        return Ok(());
    }
    verify(path, related, ceiling)?;
    *cache.lock().unwrap_or_else(PoisonError::into_inner) = Some(key);
    Ok(())
}

fn verify(path: &Path, related: &RelatedParts, ceiling: u64) -> Result<(), IqlebError> {
    let mut archive = crate::shared_archive::open_archive(path)?;
    let parts: Vec<String> = all_sheet_parts(path)
        .into_iter()
        .chain([related.strings.clone(), related.styles.clone()])
        .collect();
    let sizes: Vec<(String, u64)> = resolve_parts(&archive, &parts)
        .into_iter()
        .filter_map(|name| {
            let size = archive.by_name(&name).ok()?.size();
            Some((name, size))
        })
        .collect();
    refuse_if_inflated(path, &sizes, ceiling)
}

pub(super) fn refuse_if_inflated(
    path: &Path,
    sizes: &[(String, u64)],
    ceiling: u64,
) -> Result<(), IqlebError> {
    let total = sizes
        .iter()
        .fold(0_u64, |total, (_, size)| total.saturating_add(*size));
    if total <= ceiling {
        return Ok(());
    }
    let (largest, largest_size) = sizes
        .iter()
        .max_by_key(|(_, size)| *size)
        .map_or(("", 0), |(name, size)| (name.as_str(), *size));
    Err(IqlebError::DecompressionBomb {
        path: path.display().to_string(),
        expanded: format!(
            "{} of XML parts (the largest is '{largest}', {})",
            human_bytes(total),
            human_bytes(largest_size)
        ),
        limit: human_bytes(ceiling),
    })
}
