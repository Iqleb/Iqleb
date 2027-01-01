use std::str::FromStr;

use super::error::ModelError;
use super::limits::ModelLimits;

pub(super) const BOM: &[u8] = b"\xEF\xBB\xBF";
pub(super) const NARROWED: &str = "coordinates narrowed to single precision";

pub(super) fn raw_lines<'a>(
    data: &'a [u8],
    limits: &'a ModelLimits,
) -> impl Iterator<Item = Result<(usize, &'a [u8]), ModelError>> + 'a {
    data.split(|&byte| byte == b'\n')
        .enumerate()
        .map(move |(index, raw)| {
            limits.check_line(index + 1, raw.len())?;
            let raw = if index == 0 {
                raw.strip_prefix(BOM).unwrap_or(raw)
            } else {
                raw
            };
            Ok((index + 1, raw.strip_suffix(b"\r").unwrap_or(raw)))
        })
}

pub(super) fn utf8(raw: &[u8], number: usize) -> Result<&str, ModelError> {
    std::str::from_utf8(raw)
        .map_err(|_| ModelError::damaged(format!("line {number} is not valid UTF-8 text")))
}

pub(super) fn float(token: &str, line: usize) -> Result<f32, ModelError> {
    f32::from_str(token)
        .map_err(|_| ModelError::damaged(format!("line {line}: '{}' is not a number", clip(token))))
}

pub(super) fn narrowed(tokens: &[&str], values: [f32; 3]) -> u64 {
    tokens
        .iter()
        .zip(values)
        .filter(|(token, value)| {
            let written = token.parse::<f64>();
            written != value.to_string().parse()
                && written.is_ok_and(|n| {
                    (n - f64::from(*value)).abs() > half_last_digit(token) + n.abs() * f64::EPSILON
                })
        })
        .count() as u64
}

fn half_last_digit(token: &str) -> f64 {
    let (mantissa, exponent) = token.split_once(['e', 'E']).unwrap_or((token, "0"));
    let places = mantissa
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len());
    let exponent: i32 = exponent.parse().unwrap_or(0);
    0.5 * 10f64.powi(exponent.saturating_sub(i32::try_from(places).unwrap_or(i32::MAX)))
}

pub(super) fn clip(token: &str) -> String {
    token.chars().take(32).collect()
}

fn finite(value: f32, what: &str, index: usize) -> Result<f32, ModelError> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(ModelError::refused(
            "model-non-finite",
            format!("The {what} at index {index} is not a finite number."),
        ))
    }
}

pub(super) fn finite_all<const N: usize>(
    values: [f32; N],
    what: &str,
    index: usize,
) -> Result<[f32; N], ModelError> {
    for value in values {
        finite(value, what, index)?;
    }
    Ok(values)
}

pub(super) fn plain(text: &str) -> bool {
    !text.chars().any(char::is_control)
}
