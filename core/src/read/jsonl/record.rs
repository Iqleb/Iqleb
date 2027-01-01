use serde::de::DeserializeSeed;
use std::io::Read;
use std::path::Path;

use super::super::json::tree::{retry_with_placeholder_overflow, Json, Literals, Record};
use super::super::json::{
    comment_token, ends_inside_string, non_finite_message, non_finite_token, open_at_end,
    recursion_limit_exceeded, unpaired_surrogate, unpaired_surrogate_message, NestedLedger,
    StrictValueSeed,
};
use crate::detail::comment_marker;
use crate::{Compression, Detail, IqlebError, Ours};

pub(super) fn is_blank_line(line: &str) -> bool {
    line.bytes()
        .all(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
}

fn starts_like_json_array(path: &Path) -> bool {
    let mut head = Vec::new();
    let _ =
        super::open_after_bom(path).map(|opened| opened.reader.take(4096).read_to_end(&mut head));
    let mut significant = head.iter().filter(|b| !b.is_ascii_whitespace());
    significant.next() == Some(&b'[') && matches!(significant.next(), Some(b'{' | b']'))
}

pub(super) fn parse_line(
    path: &Path,
    line_no: usize,
    line: &str,
    unterminated: bool,
    ledger: &mut NestedLedger,
) -> Result<Record, IqlebError> {
    parse_line_unhinted(path, line_no, line, unterminated, ledger).map_err(|error| match error {
        IqlebError::InvalidData {
            detail: Detail::Ours(ref ours),
            ..
        } if matches!(**ours, Ours::FileEndsEarly) => error,
        IqlebError::InvalidData {
            path: shown,
            expected,
            detail,
        } if starts_like_json_array(path) => {
            let wrapper = match path.extension().and_then(|extension| extension.to_str()) {
                Some(extension) if Compression::from_path(path).is_compressed() => {
                    format!(".{extension}")
                }
                _ => String::new(),
            };
            IqlebError::InvalidData {
                path: shown,
                expected,
                detail: Detail::json_refused(format!(
                    "{detail}; if this is a complete JSON array, name it .json{wrapper} to read it"
                )),
            }
        }
        other => other,
    })
}

fn parse_line_unhinted(
    path: &Path,
    line_no: usize,
    line: &str,
    unterminated: bool,
    ledger: &mut NestedLedger,
) -> Result<Record, IqlebError> {
    let strict = |lits: &Literals, bytes: &[u8]| {
        let mut de = serde_json::Deserializer::from_slice(bytes);
        StrictValueSeed { path: "", lits }
            .deserialize(&mut de)
            .and_then(|value| de.end().map(|()| value))
    };
    let lits = ledger.literals(line.as_bytes());
    let parsed = strict(&lits, line.as_bytes())
        .or_else(|e| retry_with_placeholder_overflow(line.as_bytes(), e, &lits, strict));
    ledger.settle(&lits)?;
    let value = parsed.map_err(|e| {
        if unterminated && cut_line_message(line.as_bytes(), &e).is_some() {
            return IqlebError::InvalidData {
                path: path.display().to_string(),
                expected: Detail::name("JSONL"),
                detail: Detail::ours(Ours::FileEndsEarly),
            };
        }
        let text = e.to_string();
        let position = format!(" at line {} column {}", e.line(), e.column());
        let named = non_finite_token(line.as_bytes(), &e);
        let surrogate = unpaired_surrogate(line.as_bytes(), &e);
        IqlebError::InvalidData {
            path: path.display().to_string(),
            expected: Detail::name("JSONL"),
            detail: Detail::ours(Ours::JsonlLineNotJson {
                line: line_no + 1,
                col: named
                    .map(|(_, col)| col)
                    .or_else(|| surrogate.as_ref().map(|(_, col)| *col))
                    .unwrap_or(e.column()),
                message: match (named, &surrogate) {
                    (Some((token, _)), _) => non_finite_message(token),
                    (None, Some((escape, _))) => unpaired_surrogate_message(escape),
                    (None, None) if recursion_limit_exceeded(&e) => {
                        Ours::JsonNestedTooDeep.to_string()
                    }
                    (None, None) => match comment_token(line.as_bytes(), &e) {
                        Some(block) => format!(
                            "JSON has no comments; remove the {} comment",
                            comment_marker(block)
                        ),
                        None => cut_line_message(line.as_bytes(), &e).unwrap_or_else(|| {
                            if e.classify() == serde_json::error::Category::Data
                                && !text.starts_with("invalid type")
                            {
                                text.strip_suffix(&position).unwrap_or(&text).to_owned()
                            } else {
                                "the line is damaged or not valid JSON".to_owned()
                            }
                        }),
                    },
                },
            }),
        }
    })?;
    match value {
        Json::Object(record) => Ok(record),
        other => Err(IqlebError::InvalidData {
            path: path.display().to_string(),
            expected: Detail::name("JSONL"),
            detail: Detail::ours(Ours::JsonlLineNotObject {
                line: line_no + 1,
                found: other.value_type(),
            }),
        }),
    }
}

fn cut_line_message(line: &[u8], error: &serde_json::Error) -> Option<String> {
    if !error.is_eof() {
        return None;
    }
    let what = match open_at_end(line, ends_inside_string(line)) {
        Some(open) => open.sentence(),
        None if line.trim_ascii_start().starts_with(b"{") => "the record is not closed",
        None => return None,
    };
    Some(format!("{what} before the end of the line"))
}
