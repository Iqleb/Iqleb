use orc_rust::proto;
use orc_rust::reader::ChunkReader;
use orc_rust::schema::{DataType, RootDataType};
use orc_rust::stripe::StripeMetadata;
use prost::Message;
use std::collections::HashMap;
use std::path::Path;
#[cfg(test)]
use std::{cell::Cell, collections::BTreeMap, path::PathBuf, sync::Mutex};

use super::admission::{admit_scan, decompress_charged, read_stream, StripeLimits};
use super::chunks::GuardedFile;
use super::length_runs::each_length;
use super::tail::MAX_ORC_METADATA_BYTES;
use crate::read::guard::Charge;
use crate::IqlebError;

#[cfg(test)]
pub(super) static LENGTH_STEPS: Mutex<BTreeMap<PathBuf, usize>> = Mutex::new(BTreeMap::new());

#[cfg(test)]
pub(super) static STREAM_LOOKUP_STEPS: Mutex<BTreeMap<PathBuf, usize>> =
    Mutex::new(BTreeMap::new());

#[cfg(test)]
thread_local! {
    pub(super) static LIST_COLUMN_STEPS: Cell<usize> = const { Cell::new(0) };
}

pub(super) const MAX_LIST_ELEMENTS_PER_BATCH: u64 = 8 * 1024 * 1024;

pub(super) struct ListColumn {
    pub(super) column: u32,
    pub(super) parent: Option<usize>,
    pub(super) children: u64,
}

pub(super) fn list_columns(root: &RootDataType) -> Vec<ListColumn> {
    let mut found = Vec::new();
    for child in root.children() {
        collect(child.data_type(), None, &mut found);
    }
    found.sort_by_key(|list| list.column);
    let mut order = HashMap::new();
    for (at, list) in found.iter().enumerate() {
        order.entry(list.column as usize).or_insert(at);
    }
    for list in &mut found {
        list.parent = list.parent.and_then(|column| {
            #[cfg(test)]
            LIST_COLUMN_STEPS.with(|steps| steps.set(steps.get() + 1));
            order.get(&column).copied()
        });
    }
    found
}

fn collect(data_type: &DataType, parent: Option<usize>, found: &mut Vec<ListColumn>) {
    let (children, inner): (u64, Vec<&DataType>) = match data_type {
        DataType::List { child, .. } => (1, vec![child]),
        DataType::Map { key, value, .. } => (2, vec![key, value]),
        DataType::Struct { children, .. } => {
            (0, children.iter().map(|child| child.data_type()).collect())
        }
        DataType::Union { variants, .. } => (0, variants.iter().collect()),
        _ => (0, Vec::new()),
    };
    let nearest = if children > 0 {
        found.push(ListColumn {
            column: data_type.column_index() as u32,
            parent,
            children,
        });
        Some(data_type.column_index())
    } else {
        parent
    };
    for child in inner {
        collect(child, nearest, found);
    }
}

pub(super) fn stripe_footer(
    reader: &GuardedFile,
    path: &Path,
    info: &StripeMetadata,
    compression: u64,
    limits: &StripeLimits,
) -> Result<Option<(proto::StripeFooter, Charge)>, IqlebError> {
    let Ok(at) = info.footer_offset() else {
        return Ok(None);
    };
    let stream = (at, info.footer_length());
    let Some((plain, held)) = read_stream(
        reader,
        path,
        compression,
        MAX_ORC_METADATA_BYTES,
        limits,
        stream,
    )?
    else {
        return Ok(None);
    };
    Ok(proto::StripeFooter::decode(plain.as_slice())
        .ok()
        .map(|footer| (footer, held)))
}

struct Blocks {
    size: u64,
    previous: u64,
    current: u64,
    filled: u64,
    peak: u64,
    sum: u64,
    seen: u64,
}

impl Blocks {
    fn new(size: u64) -> Self {
        Self {
            size: size.max(1),
            previous: 0,
            current: 0,
            filled: 0,
            peak: 0,
            sum: 0,
            seen: 0,
        }
    }

    fn add(&mut self, length: u64, limit: u64) -> bool {
        self.seen += 1;
        self.sum = self.sum.saturating_add(length);
        self.current = self.current.saturating_add(length);
        self.peak = self.peak.max(self.previous.saturating_add(self.current));
        self.filled += 1;
        if self.filled == self.size {
            self.previous = self.current;
            self.current = 0;
            self.filled = 0;
        }
        self.seen < limit && self.peak <= MAX_LIST_ELEMENTS_PER_BATCH
    }
}

pub(super) fn peak_elements(
    reader: &GuardedFile,
    path: &Path,
    info: &StripeMetadata,
    compression: u64,
    lists: &[ListColumn],
    batch_rows: u64,
    limits: &StripeLimits,
) -> Result<Option<u64>, IqlebError> {
    let Some((footer, _held)) = stripe_footer(reader, path, info, compression, limits)? else {
        return Ok(None);
    };
    let mut offsets = Vec::new();
    let mut at = info.offset();
    for stream in &footer.streams {
        offsets.push(at);
        at = match at.checked_add(stream.length()) {
            Some(next) => next,
            None => return Ok(None),
        };
    }
    let mut length_streams = HashMap::new();
    for (at, stream) in footer.streams.iter().enumerate() {
        #[cfg(test)]
        if let Some(steps) = STREAM_LOOKUP_STEPS.lock().unwrap().get_mut(path) {
            *steps += 1;
        }
        if stream.kind() == proto::stream::Kind::Length {
            length_streams.entry(stream.column()).or_insert(at);
        }
    }
    let mut scanned: Vec<Blocks> = Vec::new();
    let mut total = 0u64;
    for list in lists {
        let (window, limit) = match list.parent {
            Some(parent) => (scanned[parent].peak, scanned[parent].sum),
            None => (batch_rows, info.number_of_rows()),
        };
        let mut blocks = Blocks::new(window);
        #[cfg(test)]
        if let Some(steps) = STREAM_LOOKUP_STEPS.lock().unwrap().get_mut(path) {
            *steps += 1;
        }
        let at = length_streams.get(&list.column).copied();
        if let (Some(at), false) = (at, limit == 0) {
            let Some(wide) = footer.columns.get(list.column as usize).map(|encoding| {
                matches!(
                    encoding.kind(),
                    proto::column_encoding::Kind::DirectV2
                        | proto::column_encoding::Kind::DictionaryV2
                )
            }) else {
                return Ok(None);
            };
            let budget = &limits.budget;
            let held_raw = admit_scan(
                path,
                budget,
                footer.streams[at].length(),
                limits.process_memory,
            )?;
            let Ok(raw) = reader.get_bytes(offsets[at], footer.streams[at].length()) else {
                return Ok(None);
            };
            let Some((plain, held_plain)) =
                decompress_charged(path, &raw, compression, limits.ceiling, limits)?
            else {
                return Ok(None);
            };
            let scanned = each_length(&plain, wide, |length| blocks.add(length, limit));
            drop((held_raw, held_plain));
            #[cfg(test)]
            if let Some(steps) = LENGTH_STEPS.lock().unwrap().get_mut(path) {
                *steps += blocks.seen as usize;
            }
            if scanned.is_none() {
                return Ok(None);
            }
        }
        blocks.peak = blocks.peak.min(MAX_LIST_ELEMENTS_PER_BATCH);
        total = total.saturating_add(blocks.peak.saturating_mul(list.children));
        scanned.push(blocks);
    }
    Ok(Some(total))
}
