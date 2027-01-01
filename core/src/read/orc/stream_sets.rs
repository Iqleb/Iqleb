use orc_rust::proto::stream::Kind;
use orc_rust::schema::{DataType, RootDataType};
use orc_rust::stripe::StripeMetadata;
use std::collections::{HashMap, HashSet};
use std::path::Path;
#[cfg(test)]
use std::{collections::BTreeMap, path::PathBuf, sync::Mutex};

use super::admission::{read_stream, StripeLimits};
use super::chunks::GuardedFile;
use super::errors::column_undecodable;
use super::list_elements::stripe_footer;
use crate::IqlebError;

#[cfg(test)]
pub(super) static DATA_STREAM_STEPS: Mutex<BTreeMap<PathBuf, usize>> = Mutex::new(BTreeMap::new());

pub(super) fn fixed_width_columns(root: &RootDataType) -> Vec<(u32, String)> {
    root.children()
        .iter()
        .filter_map(|child| {
            let column = match child.data_type() {
                DataType::Boolean { column_index }
                | DataType::Byte { column_index }
                | DataType::Short { column_index }
                | DataType::Int { column_index }
                | DataType::Long { column_index }
                | DataType::Float { column_index }
                | DataType::Double { column_index }
                | DataType::Date { column_index }
                | DataType::Timestamp { column_index }
                | DataType::TimestampWithLocalTimezone { column_index }
                | DataType::Decimal { column_index, .. } => u32::try_from(*column_index).ok()?,
                _ => return None,
            };
            Some((column, child.name().to_owned()))
        })
        .collect()
}

pub(super) fn check_data_streams(
    reader: &GuardedFile,
    path: &Path,
    info: &StripeMetadata,
    compression: u64,
    columns: &[(u32, String)],
    limits: &StripeLimits,
) -> Result<(), IqlebError> {
    if columns.is_empty() || info.number_of_rows() == 0 {
        return Ok(());
    }
    let Some((footer, _held)) = stripe_footer(reader, path, info, compression, limits)? else {
        return Ok(());
    };
    let mut at = info.offset();
    let mut present = HashMap::new();
    let mut data = HashSet::new();
    for stream in &footer.streams {
        #[cfg(test)]
        if let Some(steps) = DATA_STREAM_STEPS.lock().unwrap().get_mut(path) {
            *steps += 1;
        }
        match stream.kind() {
            Kind::Present => {
                present
                    .entry(stream.column())
                    .or_insert((at, stream.length()));
            }
            Kind::Data => {
                data.insert(stream.column());
            }
            _ => {}
        }
        at = at.saturating_add(stream.length());
    }
    if present.contains_key(&0) {
        return Ok(());
    }
    for (column, name) in columns {
        #[cfg(test)]
        if let Some(steps) = DATA_STREAM_STEPS.lock().unwrap().get_mut(path) {
            *steps += 1;
        }
        if data.contains(column) {
            continue;
        }
        let all_null = match present.get(column) {
            Some(&at) => read_stream(reader, path, compression, limits.ceiling, limits, at)?
                .and_then(|(plain, _held)| present_has_values(&plain, info.number_of_rows()))
                .is_some_and(|values| !values),
            None => false,
        };
        if !all_null {
            return Err(column_undecodable(path, name.clone()));
        }
    }
    Ok(())
}

pub(super) fn present_has_values(plain: &[u8], rows: u64) -> Option<bool> {
    let needed = usize::try_from(rows.div_ceil(8)).ok()?;
    let (seen, values) = present_runs(plain)?;
    (seen == needed).then_some(values)
}

pub(super) fn present_is_all_zero(plain: &[u8]) -> bool {
    present_runs(plain).is_some_and(|(_, values)| !values)
}

fn present_runs(plain: &[u8]) -> Option<(usize, bool)> {
    let (mut at, mut seen, mut values) = (0usize, 0usize, false);
    while at < plain.len() {
        let control = plain[at] as i8;
        at += 1;
        let (length, any) = if control >= 0 {
            let value = *plain.get(at)?;
            at += 1;
            (usize::from(control as u8) + 3, value != 0)
        } else {
            let length = usize::from(control.unsigned_abs());
            let literal = plain.get(at..at + length)?;
            at += length;
            (length, literal.iter().any(|byte| *byte != 0))
        };
        seen += length;
        values |= any;
    }
    Some((seen, values))
}
