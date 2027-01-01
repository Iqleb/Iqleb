use serde::de::DeserializeSeed;
use serde_json::Value;
use std::path::Path;

use self::position::{line_start, rebase, rebase_serde_position};
use self::record::StrictRecord;
use super::errors::invalid_json;
use super::json_value_type;
use super::nested_charge::NestedLedger;
use super::splitter::ElemStart;
use super::tree::{retry_with_placeholder_overflow, Literals, Record};
use crate::{Detail, IqlebError, Ours};

mod open_end;
mod position;
mod record;
mod skip;
#[cfg(test)]
mod tests;

pub(crate) use open_end::{ends_inside_string, open_at_end};
pub(crate) use position::{
    comment_token, non_finite_message, non_finite_token, recursion_limit_exceeded,
    unpaired_surrogate, unpaired_surrogate_message,
};
pub(crate) use record::StrictValueSeed;
pub(super) use record::StrictValueVisitor;
pub(super) use skip::Skip;

pub(super) fn parse_element(
    path: &Path,
    record_no: usize,
    bytes: &[u8],
    elem: ElemStart,
    ledger: &mut NestedLedger,
) -> Result<Record, IqlebError> {
    let strict = |lits: &Literals, bytes: &[u8]| {
        let mut de = serde_json::Deserializer::from_slice(bytes);
        StrictRecord(lits)
            .deserialize(&mut de)
            .and_then(|record| de.end().map(|()| record))
    };
    let lits = ledger.literals(bytes);
    let parsed =
        strict(&lits, bytes).or_else(|e| retry_with_placeholder_overflow(bytes, e, &lits, strict));
    ledger.settle(&lits)?;
    match parsed {
        Ok(record) => Ok(record),
        Err(e) => match serde_json::from_slice::<Value>(bytes) {
            Ok(Value::Object(_)) => Err(serde_failure(path, &e, bytes, elem.0, elem.1)),
            Ok(other) => Err(IqlebError::InvalidData {
                path: path.display().to_string(),
                expected: Detail::ours(Ours::JsonArrayOfObjects),
                detail: Detail::ours(Ours::JsonRecordNotObject {
                    record: record_no,
                    found: json_value_type(&other),
                }),
            }),
            Err(deep) if recursion_limit_exceeded(&deep) => {
                Err(serde_failure(path, &deep, bytes, elem.0, elem.1))
            }
            Err(_) => Err(serde_failure(path, &e, bytes, elem.0, elem.1)),
        },
    }
}

pub(super) fn serde_failure(
    path: &Path,
    e: &serde_json::Error,
    bytes: &[u8],
    elem_line: usize,
    elem_col: usize,
) -> IqlebError {
    super::encoding::serde_json_error(path, e)
        .or_else(|| {
            recursion_limit_exceeded(e)
                .then(|| invalid_json(path, Detail::ours(Ours::JsonNestedTooDeep)))
        })
        .or_else(|| undecodable_byte(path, e, bytes, elem_line))
        .or_else(|| {
            let block = comment_token(bytes, e)?;
            let (line, col) = rebase(e.line(), e.column(), elem_line, elem_col);
            let detail = Detail::ours(Ours::JsonComment { block, line, col });
            Some(invalid_json(path, detail))
        })
        .unwrap_or_else(|| {
            let detail = match rebase_serde_position(e, bytes, elem_line, elem_col) {
                Ok((line, col)) => Detail::ours(Ours::JsonDamaged { line, col }),
                Err(message) => Detail::json_refused(message),
            };
            invalid_json(path, detail)
        })
}

fn undecodable_byte(
    path: &Path,
    e: &serde_json::Error,
    bytes: &[u8],
    elem_line: usize,
) -> Option<IqlebError> {
    let at = line_start(bytes, e.line())? + e.column().checked_sub(1)?;
    super::encoding::invalid_utf8_at(path, bytes, elem_line, Some(at))
}
