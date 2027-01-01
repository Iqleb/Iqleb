use orc_rust::projection::ProjectionMask;
use orc_rust::proto::column_encoding::Kind as EncodingKind;
use orc_rust::proto::stream::Kind;
use orc_rust::reader::metadata::FileMetadata;
use orc_rust::schema::{DataType, RootDataType};
use orc_rust::stripe::{Stripe, StripeMetadata};
use std::collections::VecDeque;
use std::io::Read;
use std::path::Path;
#[cfg(test)]
use std::{collections::BTreeMap, path::PathBuf, sync::Mutex};

use super::admission::StripeLimits;
use super::chunks::GuardedFile;
use super::length_runs::stream_lengths;
use super::list_elements::MAX_LIST_ELEMENTS_PER_BATCH;
use crate::convert::admission::too_large;
use crate::read::guard::{charge_limit_of, charged_repeat, charged_vec, Budget, Charged};
use crate::IqlebError;

pub(super) const MAX_ARRAY_BYTES: u64 = 64 * 1024 * 1024;
const ENTRY_BYTES: u64 = 4;
const WINDOW_VALUE_BYTES: u64 = 8;

#[cfg(test)]
pub(super) static TEXT_CHARGE_STEPS: Mutex<BTreeMap<PathBuf, usize>> = Mutex::new(BTreeMap::new());

fn step(_budget: &Budget) {
    #[cfg(test)]
    if let Some(steps) = TEXT_CHARGE_STEPS.lock().unwrap().get_mut(_budget.path()) {
        *steps += 1;
    }
}

pub(super) struct Window {
    size: u64,
    values: VecDeque<u32>,
    sum: u64,
    peak: u64,
}

impl Window {
    pub(super) fn new(size: u64) -> Self {
        Self {
            size: size.max(1),
            values: VecDeque::new(),
            sum: 0,
            peak: 0,
        }
    }

    pub(super) fn add(&mut self, value: u64) {
        let value = u32::try_from(value).unwrap_or(u32::MAX);
        self.values.push_back(value);
        self.sum += u64::from(value);
        if self.values.len() as u64 > self.size {
            self.sum -= u64::from(self.values.pop_front().unwrap_or(0));
        }
        self.peak = self.peak.max(self.sum);
    }

    pub(super) fn scanned(self, parsed: Option<()>, assumed: u64) -> u64 {
        match parsed {
            Some(()) => self.peak,
            None => self.peak.max(assumed),
        }
    }
}

pub(super) struct Lengths {
    pub(super) entries: Charged<Vec<u32>>,
    pub(super) widest: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Fit {
    Rows(usize),
    Shrink(usize),
    Refused,
}

pub(super) fn fit(total: u64, rows: usize, limit: u64) -> Fit {
    if total <= limit {
        return Fit::Rows(rows);
    }
    if rows <= 1 {
        return Fit::Refused;
    }
    let fitting = u128::from(limit) * rows as u128 / u128::from(total);
    Fit::Shrink(usize::try_from(fitting).unwrap_or(rows).clamp(1, rows / 2))
}

pub(super) fn list_window(elements: u64) -> u64 {
    elements.min(MAX_LIST_ELEMENTS_PER_BATCH)
}

pub(super) fn direct_bytes(bytes: u64) -> u64 {
    bytes.min(MAX_ARRAY_BYTES)
}

pub(super) fn decoder_refuses(dictionary_bytes: u64) -> bool {
    dictionary_bytes > MAX_ARRAY_BYTES
}

fn holds_text(data_type: &DataType) -> bool {
    match data_type {
        DataType::String { .. }
        | DataType::Varchar { .. }
        | DataType::Char { .. }
        | DataType::Binary { .. } => true,
        DataType::Struct { children, .. } => {
            children.iter().any(|child| holds_text(child.data_type()))
        }
        DataType::List { child, .. } => holds_text(child),
        DataType::Map { key, value, .. } => holds_text(key) || holds_text(value),
        DataType::Union { variants, .. } => variants.iter().any(holds_text),
        _ => false,
    }
}

pub(super) fn text_projection(root: &RootDataType) -> Option<RootDataType> {
    let columns: Vec<usize> = root
        .children()
        .iter()
        .filter(|child| holds_text(child.data_type()))
        .map(|child| child.data_type().column_index())
        .collect();
    (!columns.is_empty()).then(|| root.project(&ProjectionMask::roots(root, columns)))
}

pub(super) fn dictionary_lengths<S: Read>(
    budget: &Budget,
    size: usize,
    lengths: impl Fn() -> S,
    wide: bool,
) -> Result<Option<Lengths>, IqlebError> {
    if size == 0 {
        return Ok(None);
    }
    let room = budget.remaining() / ENTRY_BYTES;
    let (mut count, mut bytes, mut widest) = (0usize, 0u64, 0u64);
    stream_lengths(lengths(), wide, |length| {
        step(budget);
        count += 1;
        bytes = bytes.saturating_add(length);
        widest = widest.max(length);
        count < size && !decoder_refuses(bytes) && count as u64 <= room
    });
    if decoder_refuses(bytes) {
        return Ok(None);
    }
    let mut entries = charged_vec::<u32>(budget, "ORC dictionary lengths", count as u64)?;
    if widest == 0 {
        return Ok(None);
    }
    stream_lengths(lengths(), wide, |length| {
        step(budget);
        entries.push(u32::try_from(length).unwrap_or(u32::MAX));
        entries.len() < count
    });
    Ok(Some(Lengths { entries, widest }))
}

fn batch_text_bytes(
    budget: &Budget,
    stripe: &Stripe,
    rows: u64,
    stripe_rows: u64,
) -> Result<u64, IqlebError> {
    let mut pending: Vec<_> = stripe
        .columns()
        .iter()
        .map(|column| (column.clone(), rows, stripe_rows))
        .collect();
    let mut text = 0u64;
    while let Some((column, window, count)) = pending.pop() {
        if !holds_text(column.data_type()) {
            continue;
        }
        let kind = column.encoding().kind();
        let wide = matches!(kind, EncodingKind::DirectV2 | EncodingKind::DictionaryV2);
        let lengths = || stripe.stream_map().get(&column, Kind::Length);
        match column.data_type() {
            DataType::String { .. }
            | DataType::Varchar { .. }
            | DataType::Char { .. }
            | DataType::Binary { .. } => {
                let mut seen = 0u64;
                let _values = charged_repeat(
                    budget,
                    "ORC batch lengths",
                    WINDOW_VALUE_BYTES,
                    window.min(count),
                )?;
                let mut batch = Window::new(window);
                if matches!(kind, EncodingKind::Dictionary | EncodingKind::DictionaryV2) {
                    let Some(Lengths { entries, widest }) =
                        dictionary_lengths(budget, column.dictionary_size(), lengths, wide)?
                    else {
                        continue;
                    };
                    let assumed = widest.saturating_mul(window.min(count));
                    let indices = stripe.stream_map().get(&column, Kind::Data);
                    let parsed = stream_lengths(indices, wide, |index| {
                        step(budget);
                        let entry = usize::try_from(index)
                            .ok()
                            .and_then(|index| entries.get(index));
                        batch.add(u64::from(entry.copied().unwrap_or(0)));
                        seen += 1;
                        seen < count
                    });
                    text = text.saturating_add(batch.scanned(parsed, assumed));
                } else {
                    let parsed = stream_lengths(lengths(), wide, |length| {
                        step(budget);
                        batch.add(length);
                        seen += 1;
                        seen < count
                    });
                    let bytes = direct_bytes(batch.scanned(parsed, MAX_ARRAY_BYTES));
                    text = text.saturating_add(bytes);
                }
            }
            DataType::List { .. } | DataType::Map { .. } => {
                let mut seen = 0u64;
                let mut elements = 0u64;
                let _values = charged_repeat(
                    budget,
                    "ORC batch lengths",
                    WINDOW_VALUE_BYTES,
                    window.min(count),
                )?;
                let mut batch = Window::new(window);
                let parsed = stream_lengths(lengths(), wide, |length| {
                    step(budget);
                    batch.add(length);
                    elements = elements.saturating_add(length);
                    seen += 1;
                    seen < count
                });
                if parsed.is_none() {
                    elements = u64::MAX;
                }
                let window = list_window(batch.scanned(parsed, MAX_LIST_ELEMENTS_PER_BATCH));
                pending.extend(
                    column
                        .children()
                        .into_iter()
                        .map(|child| (child, window, elements)),
                );
            }
            _ => pending.extend(
                column
                    .children()
                    .into_iter()
                    .map(|child| (child, window, count)),
            ),
        }
    }
    Ok(text)
}

pub(super) fn charged_rows(
    reader: &mut GuardedFile,
    path: &Path,
    metadata: &FileMetadata,
    text: &RootDataType,
    info: &StripeMetadata,
    batch_rows: usize,
    limits: &StripeLimits,
) -> Result<Option<usize>, IqlebError> {
    let Ok(stripe) = Stripe::new(reader, metadata, text, info) else {
        return Ok(None);
    };
    let limit = charge_limit_of(limits.budget.limit());
    let mut rows = batch_rows;
    loop {
        let total = batch_text_bytes(&limits.budget, &stripe, rows as u64, info.number_of_rows())?;
        match fit(total, rows, limit) {
            Fit::Rows(rows) => return Ok(Some(rows)),
            Fit::Shrink(fewer) => rows = fewer,
            Fit::Refused => {
                return Err(too_large(
                    path,
                    "a decoded row",
                    usize::try_from(total).unwrap_or(usize::MAX),
                    usize::try_from(limit).unwrap_or(usize::MAX),
                ));
            }
        }
    }
}
