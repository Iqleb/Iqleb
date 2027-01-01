use std::num::{IntErrorKind, NonZeroU32};
use std::ops::RangeInclusive;

use iqleb_core::{
    InputFormat, PngPreset, INPUT_EXTENSIONS, MAX_IMAGE_QUALITY, MAX_PDF_MARGIN_MM,
    MAX_ROW_GROUP_SIZE, MIN_IMAGE_QUALITY, MIN_ROW_GROUP_SIZE,
};

fn whole_number(flag: &str, allowed: &str, raw: &str) -> String {
    format!("{flag} must be a whole number {allowed} (got '{raw}').")
}

pub fn marker(flag: &str, raw: &str) -> Result<u8, String> {
    iqleb_core::parse_delimiter(raw).ok_or_else(|| {
        format!("{flag} must be a single ASCII character (or '\\t' for tab), got '{raw}'")
    })
}

pub fn marker_text(flag: &'static str) -> impl Fn(&str) -> Result<String, String> + Clone {
    move |raw| marker(flag, raw).map(|_| raw.to_string())
}

pub fn fixed_widths(raw: &str) -> Result<std::sync::Arc<iqleb_core::FixedWidths>, String> {
    iqleb_core::FixedWidths::parse(raw)
        .map(std::sync::Arc::new)
        .map_err(|error| format!("--fixed-widths: {error}"))
}

pub fn output_delimiter(raw: &str) -> Result<String, String> {
    iqleb_core::parse_output_delimiter(raw)
        .map(|_| raw.to_string())
        .map_err(|error| error.to_string())
}

pub fn png_preset(raw: &str) -> Result<PngPreset, String> {
    raw.parse::<PngPreset>()
        .map_err(|_| format!("--png-preset must be one of: default, fast, best (got '{raw}')."))
}

pub fn png_preset_text(raw: &str) -> Result<String, String> {
    if raw.is_empty() {
        return Ok(String::new());
    }
    png_preset(raw).map(|_| raw.to_string())
}

pub fn frame_rate(raw: &str) -> Result<f64, String> {
    let invalid = || {
        format!(
            "--frame-rate must be a number of frames per second above 0 and at most 1000, such as 25, 23.976 or 24000/1001 (got '{raw}')."
        )
    };
    let number = |text: &str| text.trim().parse::<f64>().map_err(|_| invalid());
    let rate = match raw.split_once('/') {
        Some((numerator, denominator)) => number(numerator)? / number(denominator)?,
        None => number(raw)?,
    };
    (rate.is_finite() && rate > 0.0 && rate <= 1000.0)
        .then_some(rate)
        .ok_or_else(invalid)
}

pub fn svg_size(raw: &str) -> Result<iqleb_core::SvgSize, String> {
    iqleb_core::SvgSize::parse(raw).map_err(|error| format!("--svg-size: {error}."))
}

pub fn svg_size_text(raw: &str) -> Result<String, String> {
    svg_size(raw).map(|_| raw.to_string())
}

pub fn slide_dpi(raw: &str) -> Result<u32, String> {
    let (min, max) = (iqleb_core::MIN_SLIDE_DPI, iqleb_core::MAX_SLIDE_DPI);
    raw.trim()
        .parse::<u32>()
        .ok()
        .filter(|dpi| (min..=max).contains(dpi))
        .ok_or_else(|| format!("--dpi must be a whole number from {min} to {max} (got '{raw}')."))
}

pub fn max_size(raw: &str) -> Result<u64, String> {
    let invalid = || {
        format!("--max-size must be a whole number of bytes with an optional KB, MB, GB, KiB, MiB or GiB suffix (got '{raw}').")
    };
    let trimmed = raw.trim();
    let digits = trimmed.chars().take_while(char::is_ascii_digit).count();
    let (number, suffix) = trimmed.split_at(digits);
    let unit: u64 = match suffix.trim().to_ascii_lowercase().as_str() {
        "" | "b" => 1,
        "kb" => 1_000,
        "mb" => 1_000_000,
        "gb" => 1_000_000_000,
        "kib" => 1 << 10,
        "mib" => 1 << 20,
        "gib" => 1 << 30,
        _ => return Err(invalid()),
    };
    let too_large = || {
        format!(
            "--max-size '{raw}' is too large: the largest accepted size is {}.",
            iqleb_core::counted(u64::MAX, "byte")
        )
    };
    let bytes = match number.parse::<u64>() {
        Ok(count) => count.checked_mul(unit).ok_or_else(too_large)?,
        Err(error) if *error.kind() == IntErrorKind::PosOverflow => return Err(too_large()),
        Err(_) => return Err(invalid()),
    };
    if bytes == 0 {
        return Err("--max-size must be at least 1 byte.".to_string());
    }
    Ok(bytes)
}

pub fn max_size_text(raw: &str) -> Result<String, String> {
    max_size(raw).map(|_| raw.to_string())
}

fn bounded(
    raw: &str,
    range: RangeInclusive<i128>,
    refusal: impl Fn(&str) -> String,
    malformed: impl Fn(&str) -> String,
) -> Result<i128, String> {
    match raw.parse::<i128>() {
        Ok(value) if range.contains(&value) => Ok(value),
        Ok(value) => Err(refusal(&value.to_string())),
        Err(error)
            if matches!(
                error.kind(),
                IntErrorKind::PosOverflow | IntErrorKind::NegOverflow
            ) =>
        {
            Err(refusal(raw))
        }
        Err(_) => Err(malformed(raw)),
    }
}

pub fn quality(raw: &str) -> Result<u8, String> {
    bounded(
        raw,
        i128::from(MIN_IMAGE_QUALITY)..=i128::from(MAX_IMAGE_QUALITY),
        |got| format!("--quality must be between {MIN_IMAGE_QUALITY} and {MAX_IMAGE_QUALITY} (got {got})."),
        |got| whole_number("--quality", &format!("from {MIN_IMAGE_QUALITY} to {MAX_IMAGE_QUALITY}"), got),
    )
    .map(|value| value as u8)
}

pub fn margin(raw: &str) -> Result<u32, String> {
    bounded(
        raw,
        0..=i128::from(MAX_PDF_MARGIN_MM),
        |got| format!("--margin must be between 0 and {MAX_PDF_MARGIN_MM} (got {got})."),
        |got| {
            whole_number(
                "--margin",
                &format!("of millimetres from 0 to {MAX_PDF_MARGIN_MM}"),
                got,
            )
        },
    )
    .map(|value| value as u32)
}

pub fn row_group_size(raw: &str) -> Result<usize, String> {
    bounded(
        raw,
        MIN_ROW_GROUP_SIZE as i128..=MAX_ROW_GROUP_SIZE as i128,
        |got| format!("--row-group-size must be between 1,024 and 10,000,000 (got {got})."),
        |got| whole_number("--row-group-size", "from 1,024 to 10,000,000", got),
    )
    .map(|value| value as usize)
}

pub fn jobs(raw: &str) -> Result<usize, String> {
    raw.parse::<usize>()
        .ok()
        .filter(|&jobs| jobs >= 1)
        .ok_or_else(|| whole_number("--jobs", "of at least 1", raw))
}

pub fn whole_in<T>(
    flag: &'static str,
    range: RangeInclusive<T>,
    allowed: &'static str,
) -> impl Fn(&str) -> Result<T, String> + Clone
where
    T: std::str::FromStr + PartialOrd + Clone,
{
    move |raw| {
        raw.parse::<T>()
            .ok()
            .filter(|value| range.contains(value))
            .ok_or_else(|| whole_number(flag, allowed, raw))
    }
}

pub fn split_rows(raw: &str) -> Result<NonZeroU32, String> {
    raw.parse::<NonZeroU32>()
        .ok()
        .filter(|rows| rows.get() <= 1_048_575)
        .ok_or_else(|| whole_number("--split-rows", "from 1 to 1,048,575", raw))
}

pub fn input_format(raw: &str) -> Result<String, String> {
    match InputFormat::from_token(raw) {
        Some(InputFormat::TextClipping) => Ok("textclipping".to_string()),
        Some(_) => Ok(raw.to_string()),
        None => Err(format!(
            "--from '{raw}' isn't a known input format. Use one of: {}, html-tables.",
            INPUT_EXTENSIONS.join(", ")
        )),
    }
}

#[cfg(test)]
mod max_size_tests;
