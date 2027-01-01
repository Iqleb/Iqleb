use std::io::BufRead;

use calamine::{CellErrorType, Data, ExcelDateTime, ExcelDateTimeType};
use quick_xml::events::Event;
use quick_xml::Reader;

use super::super::shared_strings::{
    concat_runs, resolve_general_ref, unescape_excel_control_chars, RunsError, SharedStringReader,
};
use super::super::styles::{classification_at, Classification};
use super::errors::{parse_error, truncated_error, xml_error};
use super::window::{read_event, window_error, CellWindow};
use crate::IqlebError;

pub(super) const EMPTY_STRING_FORMULA: &str = "\"\"";

pub(super) fn read_cell_value<R: BufRead>(
    xml: &mut Reader<CellWindow<R>>,
    buf: &mut Vec<u8>,
) -> Result<(Option<String>, Option<String>, bool, bool), IqlebError> {
    let mut v_text: Option<String> = None;
    let mut inline_text: Option<String> = None;
    let mut depth: u32 = 0;
    let mut in_v = false;
    let mut has_formula = false;
    let mut in_f = false;
    let mut f_text = String::new();

    loop {
        buf.clear();
        match read_event(xml, buf)? {
            Event::Start(e) => {
                if depth == 0 && e.local_name().as_ref() == "f" {
                    has_formula = true;
                    in_f = true;
                }
                if depth == 0 && e.local_name().as_ref() == "is" {
                    let allowance = xml.get_ref().depth.remaining();
                    let runs = concat_runs(xml, buf, allowance).map_err(|error| match error {
                        RunsError::Xml(error) => window_error(xml, error),
                        RunsError::TooDeep(nested) => xml.get_ref().depth.refusal(nested),
                    });
                    inline_text = Some(runs?);
                    xml.get_mut().depth.close();
                    continue;
                }
                if depth == 0 && e.local_name().as_ref() == "v" {
                    in_v = true;
                }
                depth += 1;
            }
            Event::Text(t) if in_f => {
                if f_text.len() < EMPTY_STRING_FORMULA.len() + 1 {
                    f_text.push_str(&t.xml10_content());
                }
            }
            Event::Text(t) if in_v => {
                let decoded = t.xml10_content();
                v_text.get_or_insert_with(String::new).push_str(&decoded);
            }
            Event::CData(t) if in_v => {
                let decoded = t.xml10_content();
                v_text.get_or_insert_with(String::new).push_str(&decoded);
            }
            Event::GeneralRef(r) if in_v => {
                v_text
                    .get_or_insert_with(String::new)
                    .push(resolve_general_ref(&r).map_err(xml_error)?);
            }
            Event::Empty(e) if depth == 0 && e.local_name().as_ref() == "v" => {
                v_text.get_or_insert_with(String::new);
            }
            Event::Empty(e) if depth == 0 && e.local_name().as_ref() == "f" => {
                has_formula = true;
            }
            Event::End(e) => {
                if depth == 0 {
                    break;
                }
                depth -= 1;
                if depth == 0 && e.local_name().as_ref() == "f" {
                    in_f = false;
                }
                if depth == 0 && e.local_name().as_ref() == "v" {
                    in_v = false;
                    let raw = v_text.get_or_insert_with(String::new);
                    if let std::borrow::Cow::Owned(decoded) = unescape_excel_control_chars(raw) {
                        *raw = decoded;
                    }
                }
            }
            Event::Eof => return Err(truncated_error()),
            _ => {}
        }
    }
    Ok((
        v_text,
        inline_text,
        has_formula,
        f_text == EMPTY_STRING_FORMULA,
    ))
}

pub(super) fn build_data(
    cell_type: Option<&str>,
    v_text: Option<String>,
    inline_text: Option<String>,
    style_index: Option<u32>,
    styles: &[Classification],
    shared: &mut SharedStringReader,
    is_1904: bool,
) -> Result<Data, IqlebError> {
    match cell_type {
        Some("s") => {
            let text = v_text.unwrap_or_default();
            if text.trim().is_empty() {
                return Ok(Data::Empty);
            }
            let index: u32 = text
                .trim()
                .parse()
                .map_err(|_| parse_error(&format!("shared string index {text:?}")))?;
            Ok(Data::String(shared.resolve(index)?))
        }
        Some("inlineStr") => Ok(Data::String(inline_text.unwrap_or_default())),
        Some("str") => Ok(Data::String(v_text.unwrap_or_default())),
        Some("b") => match v_text.as_deref() {
            Some("1") => Ok(Data::Bool(true)),
            Some("0") => Ok(Data::Bool(false)),
            None => Ok(Data::Empty),
            Some(text) => Err(parse_error(&format!("boolean cell value {text:?}"))),
        },
        Some("d") => Ok(match v_text.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => Data::DateTimeIso(text.to_string()),
            _ => Data::Empty,
        }),
        Some("e") => Ok(Data::Error(CellErrorType::NA)),
        _ => numeric_or_empty(v_text, style_index, styles, is_1904),
    }
}

pub(super) const EPOCH_1904_DATE: &str = "1904-01-01";

pub(super) fn numeric_or_empty(
    v_text: Option<String>,
    style_index: Option<u32>,
    styles: &[Classification],
    is_1904: bool,
) -> Result<Data, IqlebError> {
    let Some(text) = v_text else {
        return Ok(Data::Empty);
    };
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(Data::Empty);
    }
    let value: f64 = trimmed
        .parse()
        .map_err(|_| parse_error(&format!("numeric cell value {trimmed:?}")))?;
    Ok(match classification_at(styles, style_index) {
        Classification::Other => Data::Float(value),
        Classification::ZeroPadded(padding) => padding
            .padded(value)
            .map_or(Data::Float(value), Data::String),
        Classification::DateOnly if is_1904 && value == 0.0 => {
            Data::DateTimeIso(EPOCH_1904_DATE.to_string())
        }
        Classification::DateTime | Classification::DateOnly => Data::DateTime(ExcelDateTime::new(
            value,
            ExcelDateTimeType::DateTime,
            is_1904,
        )),
        Classification::TimeDelta => Data::DateTime(ExcelDateTime::new(
            value,
            ExcelDateTimeType::TimeDelta,
            is_1904,
        )),
    })
}
