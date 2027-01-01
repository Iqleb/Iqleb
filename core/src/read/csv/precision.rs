use arrow::array::{Float64Array, PrimitiveArray, RecordBatch, StringArray};
use arrow::datatypes::Float64Type;
use arrow::datatypes::SchemaRef;
use arrow::util::display::array_value_to_string;

use std::collections::HashMap;
use std::sync::Arc;

use crate::note::{NoteKind, PrecisionTally};

pub(super) const POWERS: [u128; 23] = {
    let mut table = [1u128; 23];
    let mut at = 1;
    while at < table.len() {
        table[at] = table[at - 1] * 10;
        at += 1;
    }
    table
};
pub(super) const SAFE_DIGITS: u64 = 1_000_000_000_000_000;

pub(super) fn plain_decimal(text: &str) -> Option<(u64, u32)> {
    let bytes = text.as_bytes();
    let bytes = match bytes.first()? {
        b'-' | b'+' => &bytes[1..],
        _ => bytes,
    };
    if bytes.len() > 20 {
        return None;
    }
    let (mut digits, mut dot, mut invalid) = (0u64, bytes.len(), false);
    for (at, &byte) in bytes.iter().enumerate() {
        let digit = byte.wrapping_sub(b'0');
        if digit <= 9 {
            digits = digits.wrapping_mul(10).wrapping_add(u64::from(digit));
        } else if byte == b'.' && dot == bytes.len() {
            dot = at;
        } else {
            invalid = true;
        }
    }
    let mut scale = (bytes.len() - dot).saturating_sub(1) as u32;
    while scale > 0 && digits.is_multiple_of(10) {
        digits /= 10;
        scale -= 1;
    }
    (scale > 0 && !invalid).then_some((digits, scale))
}

pub(super) fn digits_survive(number: f64, digits: u64, scale: u32) -> Option<bool> {
    let bits = number.abs().to_bits();
    let exponent = i32::try_from(bits >> 52).ok()?;
    let mantissa = (bits & ((1 << 52) - 1)) | (1 << 52);
    let shift = u32::try_from(1075 - exponent).ok()?;
    if !(1..=63).contains(&shift) || mantissa == 1 << 52 || scale > 22 || exponent == 0x7ff {
        return None;
    }
    let unit = 1u128 << shift;
    let nearest = |places: u32| {
        let product = u128::from(mantissa) * POWERS[places as usize];
        let remainder = product & (unit - 1);
        (remainder * 2 != unit).then_some((
            (product >> shift) + u128::from(remainder * 2 > unit),
            product,
        ))
    };
    if nearest(scale)?.0 != u128::from(digits) {
        return Some(false);
    }
    let (coarser, product) = nearest(scale - 1)?;
    let reach = (coarser * unit).abs_diff(product) * 2;
    let width = POWERS[scale as usize - 1];
    Some(reach > width)
}

pub(super) fn significant_digits(text: &str, digits: &mut Vec<u8>) {
    digits.clear();
    for byte in text.bytes() {
        match byte {
            b'e' | b'E' => break,
            b'0'..=b'9' if byte != b'0' || !digits.is_empty() => digits.push(byte),
            _ => {}
        }
    }
    digits.truncate(
        digits
            .iter()
            .rposition(|b| *b != b'0')
            .map_or(0, |at| at + 1),
    );
}

pub(super) fn digits_written(number: f64, cell: &str) -> bool {
    let (mut cell_digits, mut written) = (Vec::new(), Vec::new());
    significant_digits(cell, &mut cell_digits);
    let shown = array_value_to_string(&Float64Array::from(vec![number]), 0).unwrap_or_default();
    significant_digits(&shown, &mut written);
    cell_digits == written
}

pub(super) fn changes_digits(cell: &str, number: f64) -> bool {
    if cell.len() <= 15 {
        return false;
    }
    let survives = match plain_decimal(cell) {
        Some((digits, _)) if digits < SAFE_DIGITS => Some(true),
        Some((digits, scale)) => digits_survive(number, digits, scale),
        None => None,
    };
    !survives.unwrap_or_else(|| digits_written(number, cell))
}

pub(super) fn changed_digits(text: &StringArray, parsed: &PrimitiveArray<Float64Type>) -> u64 {
    text.iter()
        .zip(parsed.values())
        .filter(|(cell, number)| cell.is_some_and(|cell| changes_digits(cell, **number)))
        .count() as u64
}

pub(super) const CHANGED_DIGITS: &str = "iqleb:changed-digits";
pub(super) const DROPPED_ZONES: &str = "iqleb:dropped-zones";

pub(super) type Tallies = [(&'static str, PrecisionTally); 2];

pub(super) fn tallies(schema: &SchemaRef) -> Tallies {
    let columns: Arc<[String]> = schema.fields().iter().map(|f| f.name().clone()).collect();
    [
        (CHANGED_DIGITS, NoteKind::DecimalPrecision),
        (DROPPED_ZONES, NoteKind::TimestampZoneDropped),
    ]
    .map(|(key, kind)| (key, PrecisionTally::new(kind, columns.clone())))
}

pub(super) fn tallied(tally: &mut Vec<String>, column: usize, cells: u64) {
    if cells > 0 {
        tally.push(format!("{column}:{cells}"));
    }
}

pub(super) fn counted_schema(
    schema: &SchemaRef,
    changed: Vec<String>,
    zones: Vec<String>,
) -> SchemaRef {
    let metadata: HashMap<_, _> = [(CHANGED_DIGITS, changed), (DROPPED_ZONES, zones)]
        .into_iter()
        .filter(|(_, cells)| !cells.is_empty())
        .map(|(key, cells)| (key.to_string(), cells.join(",")))
        .collect();
    if metadata.is_empty() {
        return schema.clone();
    }
    Arc::new(schema.as_ref().clone().with_metadata(metadata))
}

pub(super) fn delivered(batch: RecordBatch, schema: &SchemaRef, tallies: &Tallies) -> RecordBatch {
    let metadata = batch.schema().metadata().clone();
    for (key, tally) in tallies {
        tally.deliver(
            metadata
                .get(*key)
                .map(|encoded| {
                    encoded
                        .split(',')
                        .filter_map(|pair| pair.split_once(':'))
                        .filter_map(|(at, cells)| Some((at.parse().ok()?, cells.parse().ok()?)))
                        .collect()
                })
                .unwrap_or_default(),
        );
    }
    let stripped = tallies
        .iter()
        .any(|(key, _)| metadata.contains_key(*key))
        .then(|| RecordBatch::try_new(schema.clone(), batch.columns().to_vec()).ok())
        .flatten();
    stripped.unwrap_or(batch)
}
