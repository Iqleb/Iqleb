use std::fmt;

pub const MAX_FIXED_COLUMNS: usize = 4096;
pub const MAX_FIXED_LINE_CHARS: usize = 1 << 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixedWidths {
    columns: Vec<(usize, usize)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixedWidthsError {
    message: String,
    reason: &'static str,
    item: Option<String>,
}

impl FixedWidthsError {
    pub fn reason(&self) -> &'static str {
        self.reason
    }

    pub fn item(&self) -> Option<&str> {
        self.item.as_deref()
    }
}

impl fmt::Display for FixedWidthsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for FixedWidthsError {}

fn refuse<T>(
    raw: &str,
    reason: &'static str,
    item: Option<&str>,
    why: impl fmt::Display,
) -> Result<T, FixedWidthsError> {
    Err(FixedWidthsError {
        message: format!(
            "'{raw}' is not a column layout: {why}. Give widths such as 10,5,8, or 1-based inclusive start-end pairs such as 1-10,11-15,16-23"
        ),
        reason,
        item: item.map(str::to_owned),
    })
}

fn number(raw: &str, item: &str) -> Result<usize, FixedWidthsError> {
    match item.parse::<usize>() {
        Ok(value) if (1..=MAX_FIXED_LINE_CHARS).contains(&value) => Ok(value),
        Ok(0) => refuse(raw, "zero", None, "a position or width of 0"),
        Ok(_) => refuse(
            raw,
            "too-large",
            None,
            format_args!("a position or width above {MAX_FIXED_LINE_CHARS}"),
        ),
        Err(_) => refuse(
            raw,
            "not-a-number",
            Some(item),
            format_args!("'{item}' is not a whole number"),
        ),
    }
}

impl FixedWidths {
    pub fn parse(raw: &str) -> Result<Self, FixedWidthsError> {
        let items: Vec<&str> = raw.split(',').map(str::trim).collect();
        if items.iter().any(|item| item.is_empty()) {
            return refuse(raw, "empty-entry", None, "it has an empty entry");
        }
        if items.len() > MAX_FIXED_COLUMNS {
            return refuse(
                raw,
                "too-many-columns",
                None,
                format_args!("it has more than {MAX_FIXED_COLUMNS} columns"),
            );
        }
        let pairs = items.iter().filter(|item| item.contains('-')).count();
        if pairs != 0 && pairs != items.len() {
            return refuse(raw, "mixed", None, "it mixes widths and start-end pairs");
        }
        let mut columns = Vec::new();
        let mut next = 1usize;
        for item in items {
            let (start, end) = if pairs == 0 {
                let width = number(raw, item)?;
                (next, next + width - 1)
            } else {
                let Some((start, end)) = item.split_once('-') else {
                    return refuse(
                        raw,
                        "malformed-pair",
                        Some(item),
                        "a start-end pair is malformed",
                    );
                };
                (number(raw, start.trim())?, number(raw, end.trim())?)
            };
            if end < start {
                return refuse(
                    raw,
                    "ends-before-start",
                    Some(item),
                    format_args!("'{item}' ends before it starts"),
                );
            }
            if start < next {
                return refuse(
                    raw,
                    "overlaps",
                    Some(item),
                    format_args!("'{item}' overlaps the column before it"),
                );
            }
            if end > MAX_FIXED_LINE_CHARS {
                return refuse(
                    raw,
                    "too-large",
                    None,
                    format_args!("a column ends past position {MAX_FIXED_LINE_CHARS}"),
                );
            }
            columns.push((start - 1, end - start + 1));
            next = end + 1;
        }
        Ok(Self { columns })
    }

    pub fn columns(&self) -> &[(usize, usize)] {
        &self.columns
    }

    pub fn line_chars(&self) -> usize {
        self.columns
            .last()
            .map_or(0, |(start, width)| start + width)
    }
}
