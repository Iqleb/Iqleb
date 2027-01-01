use std::borrow::Cow;
use std::collections::HashMap;
use std::io::BufRead;

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

use super::element_depth::ElementDepth;
use crate::read::xml_attributes::unchecked_attributes;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Classification {
    Other,
    DateTime,
    DateOnly,
    TimeDelta,
    ZeroPadded(ZeroPadding),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ZeroPadding {
    width: u8,
    pads_zero: bool,
    pads_negative: bool,
}

pub(super) const MAX_PADDED_DIGITS: usize = 32;
const MAX_PADDED_VALUE: f64 = 9_007_199_254_740_992.0;

pub(super) fn is_exact_whole(value: f64) -> bool {
    value.fract() == 0.0 && value.abs() <= MAX_PADDED_VALUE
}

impl ZeroPadding {
    fn of(code: &str) -> Option<Self> {
        let code = code.strip_suffix(";@").unwrap_or(code);
        let section = first_section(code);
        let other_sections = code[section.len()..].matches(';').count();
        let digits = match section.strip_prefix('[').and_then(|s| s.split_once(']')) {
            Some((prefix, digits)) if is_colour_or_locale(prefix) => digits,
            _ => section,
        };
        let zeros = digits.trim_start_matches('#');
        let is_padding = (2..=MAX_PADDED_DIGITS).contains(&zeros.len())
            && zeros.bytes().all(|digit| digit == b'0');
        is_padding.then_some(Self {
            width: zeros.len() as u8,
            pads_zero: other_sections < 2,
            pads_negative: other_sections == 0,
        })
    }

    pub(super) fn padded(self, value: f64) -> Option<String> {
        let applies = is_exact_whole(value)
            && (value != 0.0 || self.pads_zero)
            && (value >= 0.0 || self.pads_negative);
        let digits = (value.abs() as u64).to_string();
        let width = usize::from(self.width);
        (applies && digits.len() < width).then(|| {
            let sign = if value < 0.0 { "-" } else { "" };
            format!("{sign}{digits:0>width$}")
        })
    }
}

fn is_colour_or_locale(prefix: &str) -> bool {
    prefix.starts_with("$-")
        || matches!(
            prefix.to_ascii_lowercase().as_str(),
            "black" | "blue" | "cyan" | "green" | "magenta" | "red" | "white" | "yellow"
        )
}

fn builtin_classification(id: u32) -> Classification {
    match id {
        46 | 79 => Classification::TimeDelta,
        14..=17 | 71..=74 | 81 => Classification::DateOnly,
        14..=22 | 27..=36 | 45 | 47 | 50..=58 | 75..=78 | 80 => Classification::DateTime,
        _ => Classification::Other,
    }
}

fn is_duration_token(content: &str) -> bool {
    matches!(
        content.to_ascii_lowercase().as_str(),
        "h" | "hh" | "m" | "mm" | "s" | "ss"
    )
}

fn starts_with_ignore_case(chars: &[char], word: &str) -> bool {
    chars.len() >= word.len()
        && chars
            .iter()
            .zip(word.chars())
            .all(|(c, w)| c.to_ascii_lowercase() == w)
}

fn is_era_or_weekday_token(chars: &[char]) -> bool {
    match chars[0].to_ascii_lowercase() {
        'e' => !matches!(chars.get(1), Some('+' | '-')),
        'g' => starts_with_ignore_case(chars, "gg"),
        'a' => starts_with_ignore_case(chars, "aaa") || starts_with_ignore_case(chars, "a/p"),
        _ => false,
    }
}

fn first_section(code: &str) -> &str {
    let mut in_quotes = false;
    let mut chars = code.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => in_quotes = !in_quotes,
            ';' if !in_quotes => return &code[..i],
            '\\' => {
                chars.next();
            }
            _ => {}
        }
    }
    code
}

pub(super) fn detect_custom_format(code: &str) -> Classification {
    let section: Vec<char> = first_section(code).chars().collect();
    let mut in_quotes = false;
    let mut bracket_depth: u32 = 0;
    let mut bracket_start: Option<usize> = None;
    let mut has_placeholder = false;
    let mut has_era_token = false;
    let mut i = 0;

    while i < section.len() {
        let c = section[i];
        if in_quotes {
            if c == '"' {
                in_quotes = false;
            }
            i += 1;
            continue;
        }
        match c {
            '"' => {
                in_quotes = true;
                i += 1;
                continue;
            }
            '\\' | '_' | '*' => {
                i += 2;
                continue;
            }
            '[' => {
                bracket_depth += 1;
                bracket_start = Some(i + 1);
                i += 1;
                continue;
            }
            ']' => {
                if bracket_depth > 0 {
                    bracket_depth -= 1;
                    if let Some(start) = bracket_start.take() {
                        let content: String = section[start..i].iter().collect();
                        if is_duration_token(&content) {
                            return Classification::TimeDelta;
                        }
                    }
                }
                i += 1;
                continue;
            }
            _ => {}
        }
        if bracket_depth == 0 {
            if starts_with_ignore_case(&section[i..], "general") {
                i += "general".len();
                continue;
            }
            if matches!(c.to_ascii_lowercase(), 'y' | 'm' | 'd' | 'h' | 's') {
                return Classification::DateTime;
            }
            has_placeholder |= matches!(c, '0' | '#' | '?');
            has_era_token |= is_era_or_weekday_token(&section[i..]);
        }
        i += 1;
    }
    if has_era_token && !has_placeholder {
        return Classification::DateTime;
    }
    Classification::Other
}

fn has_time_part(code: &str) -> bool {
    let mut in_quotes = false;
    let mut in_brackets = false;
    let mut chars = code.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => in_quotes = !in_quotes,
            _ if in_quotes => {}
            '\\' | '_' | '*' => {
                chars.next();
            }
            '[' => in_brackets = true,
            ']' => in_brackets = false,
            _ if !in_brackets && matches!(c.to_ascii_lowercase(), 'h' | 's') => return true,
            _ => {}
        }
    }
    false
}

fn classify_custom_format(code: &str) -> Classification {
    match detect_custom_format(code) {
        Classification::DateTime if !has_time_part(first_section(code)) => Classification::DateOnly,
        Classification::Other => {
            ZeroPadding::of(code).map_or(Classification::Other, Classification::ZeroPadded)
        }
        other => other,
    }
}

pub(super) fn date_only_format(id: u32, code: Option<&str>) -> bool {
    let class = code.map_or_else(|| builtin_classification(id), classify_custom_format);
    class == Classification::DateOnly
}

pub(super) fn date_like_format(id: u32, code: Option<&str>) -> bool {
    builtin_classification(id) != Classification::Other || code.is_some_and(calamine_date_format)
}

fn calamine_date_format(format: &str) -> bool {
    let mut escaped = false;
    let mut is_quote = false;
    let mut brackets = 0u8;
    let mut prev = ' ';
    let mut hms = false;
    let mut ap = false;
    for s in format.chars() {
        match (s, escaped, is_quote, ap, brackets) {
            (_, true, ..) => escaped = false,
            ('_' | '\\' | '*', ..) => escaped = true,
            ('"', _, true, _, _) => is_quote = false,
            (_, _, true, _, _) => (),
            ('"', _, _, _, _) => is_quote = true,
            (';', ..) => return false,
            ('[', ..) => brackets += 1,
            (']', .., 1) if hms => return true,
            (']', ..) => brackets = brackets.saturating_sub(1),
            ('a' | 'A', _, _, false, 0) => ap = true,
            ('p' | 'm' | '/' | 'P' | 'M', _, _, true, 0) => return true,
            ('d' | 'm' | 'h' | 'y' | 's' | 'D' | 'M' | 'H' | 'Y' | 'S', _, _, false, 0) => {
                return true
            }
            _ => {
                if !(hms && s.eq_ignore_ascii_case(&prev)) {
                    hms = prev == '[' && matches!(s, 'm' | 'h' | 's' | 'M' | 'H' | 'S');
                }
            }
        }
        prev = s;
    }
    false
}

pub(super) fn attr_value(tag: &BytesStart, name: &str) -> Option<String> {
    let raw = unchecked_attributes(tag)
        .flatten()
        .find(|a| a.key.as_ref() == name)?;
    decode_and_unescape(&raw.value)
}

pub(super) fn decode_and_unescape(raw: &str) -> Option<String> {
    quick_xml::escape::unescape(raw).ok().map(Cow::into_owned)
}

pub(super) fn decode_and_unescape_attribute(raw: Cow<'_, str>) -> Option<Cow<'_, str>> {
    match raw {
        Cow::Borrowed(raw) => quick_xml::escape::unescape(raw).ok(),
        Cow::Owned(raw) => decode_and_unescape(&raw).map(Cow::Owned),
    }
}

fn attr_u32(tag: &BytesStart, name: &str) -> Option<u32> {
    attr_value(tag, name).and_then(|v| v.parse().ok())
}

use super::damaged::xml_error;
use crate::{Detail, IqlebError};

fn truncated_error() -> IqlebError {
    IqlebError::ReadFailed {
        path: String::new(),
        detail: Detail::workbook_damaged("truncated styles XML"),
    }
}

pub(super) fn parse_styles_xml<R: BufRead>(input: R) -> Result<Vec<Classification>, IqlebError> {
    let mut custom: HashMap<u32, Classification> = HashMap::new();
    let mut xfs: Vec<Classification> = Vec::new();
    let mut saw_stylesheet = false;
    let mut closed_stylesheet = false;
    let mut in_cell_xfs = false;

    let mut reader = Reader::from_reader(input);
    let mut buf = Vec::new();
    let mut depth = ElementDepth::new("xl/styles.xml");

    loop {
        buf.clear();
        let event = reader.read_event_into(&mut buf).map_err(xml_error)?;
        match &event {
            Event::Start(e) | Event::Empty(e) => {
                let empty = matches!(event, Event::Empty(_));
                if !empty {
                    depth.open()?;
                }
                match e.local_name().as_ref() {
                    "styleSheet" => {
                        saw_stylesheet = true;
                        closed_stylesheet |= empty;
                    }
                    "cellXfs" => in_cell_xfs |= !empty,
                    "xf" if in_cell_xfs => {
                        let id = attr_u32(e, "numFmtId").unwrap_or(0);
                        xfs.push(
                            custom
                                .get(&id)
                                .copied()
                                .unwrap_or_else(|| builtin_classification(id)),
                        );
                    }
                    "numFmt" => {
                        if let (Some(id), Some(code)) =
                            (attr_u32(e, "numFmtId"), attr_value(e, "formatCode"))
                        {
                            custom.insert(id, classify_custom_format(&code));
                        }
                    }
                    _ => {}
                }
            }
            Event::End(e) => {
                depth.close();
                if e.local_name().as_ref() == "styleSheet" {
                    closed_stylesheet = true;
                } else if e.local_name().as_ref() == "cellXfs" {
                    in_cell_xfs = false;
                }
            }
            Event::Eof => {
                if !saw_stylesheet || !closed_stylesheet || in_cell_xfs {
                    return Err(truncated_error());
                }
                break;
            }
            _ => {}
        }
    }
    Ok(xfs)
}

pub(super) fn classification_at(
    table: &[Classification],
    style_index: Option<u32>,
) -> Classification {
    style_index
        .and_then(|i| table.get(i as usize))
        .copied()
        .unwrap_or(Classification::Other)
}

#[cfg(test)]
mod tests;
