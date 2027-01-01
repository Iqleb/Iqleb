use crate::detail::{Detail, Ours};
use crate::format::{Family, InputFormat, OutputFormat};
use std::fmt;
use std::path::Path;

pub(super) fn excel_date_message(path: &str, column: &str, value: &str) -> String {
    let in_year_range =
        matches!(value.split('-').next(), Some(year) if year.len() == 4 && year != "0000");
    let input = match path
        .rsplit('.')
        .next()
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("csv") => "CSV",
        Some("jsonl") => "JSONL",
        Some("parquet") => "Parquet",
        Some("arrow" | "feather") => "Arrow IPC",
        _ => "",
    };
    let options: &[&str] = if in_year_range {
        &["CSV", "JSONL", "Parquet"]
    } else {
        &["Parquet", "Arrow IPC"]
    };
    let mut options: Vec<&str> = options.iter().copied().filter(|o| *o != input).collect();
    let last = options.pop().unwrap_or_default();
    let advice = match options.as_slice() {
        [] => last.to_string(),
        [only] => format!("{only} or {last}"),
        many => format!("{}, or {last}", many.join(", ")),
    };
    let subject = if value.starts_with("1899-12-31T") {
        format!(
            "supports dates from 1900-01-01 through 9999-12-31, not a time of day alone; column '{column}' of '{path}' contains {value}, a time of day"
        )
    } else {
        format!(
            "supports dates from 1900-01-01 through 9999-12-31; column '{column}' of '{path}' contains {value}"
        )
    };
    format!("Excel format {subject}. Convert to {advice} instead.")
}

const ECHOED_NAME_CHARS: usize = 40;

pub(crate) fn bounded_name(name: &str) -> String {
    if name.chars().count() <= ECHOED_NAME_CHARS {
        return name.to_string();
    }
    name.chars()
        .take(ECHOED_NAME_CHARS)
        .chain(std::iter::once('…'))
        .collect()
}

pub(super) fn excel_cell_length_message(
    path: &str,
    column: &str,
    position: u64,
    (row, line): (u64, Option<u64>),
    length: u64,
) -> String {
    if row == 0 {
        format!(
            "Excel format supports up to 32,767 characters in a column name; column {position} of '{path}' (starting '{column}') has {}. Shorten the name or convert to CSV, JSONL, or Parquet instead.",
            crate::read::dimensions::group_digits(length)
        )
    } else {
        let at = line.map_or(format!("in record {row}"), |line| format!("on line {line}"));
        format!(
            "Excel format supports up to 32,767 characters in a cell; column '{column}' of '{path}' holds {} {at}. Shorten the value or convert to CSV, JSONL, or Parquet instead.",
            crate::read::dimensions::counted(length, "character")
        )
    }
}

pub(super) fn duplicate_column_message(name: &str, format: Option<InputFormat>) -> String {
    let name = bounded_name(name);
    match format {
        Some(format) => format!(
            "Column '{name}' appears twice in the {format} schema — Iqleb needs unique column names, so rename one in the program that wrote the file."
        ),
        None => format!("Column '{name}' appears twice — fix the header row and try again."),
    }
}

pub(super) fn without_final_stop(detail: &Detail) -> String {
    let text = detail.to_string();
    match text.strip_suffix('.') {
        Some(stripped) => stripped.to_string(),
        None => text,
    }
}

pub(super) fn unsupported_conversion_reason(
    from: InputFormat,
    to: OutputFormat,
) -> (&'static str, String) {
    if from.family() != to.family() {
        (
            "cross-family",
            cross_family_reason(from, from.family(), to, to.family()),
        )
    } else if InputFormat::from_extension(to.extension()) == Some(from) {
        let reencode = match from {
            InputFormat::Flac => {
                ", or set the sample rate, channels or FLAC level to re-encode it (--sample-rate, --channels or --flac-level on the command line)"
            }
            InputFormat::Wav | InputFormat::Aiff | InputFormat::M4a => {
                ", or set the sample rate or channels to re-encode it (--sample-rate or --channels on the command line)"
            }
            _ => "",
        };
        (
            "same-family",
            format!("the file is already in that format. Pick a different target{reencode}."),
        )
    } else {
        (
            "unsupported-pair",
            "Iqleb has no converter between these two formats. Pick a different target."
                .to_string(),
        )
    }
}

pub(super) fn cross_family_reason(
    from: impl fmt::Display,
    from_family: Family,
    to: impl fmt::Display,
    to_family: Family,
) -> String {
    format!(
        "{from} is {}, and {to} is {}. Iqleb has no converter between these two formats.",
        from_family.label(),
        to_family.label(),
    )
}

pub(super) fn family_tag(family: Family) -> &'static str {
    match family {
        Family::Tabular => "tabular",
        Family::Image => "image",
        Family::Document => "document",
        Family::Presentation => "presentation",
        Family::Audio => "audio",
        Family::Video => "video",
        Family::Subtitle => "subtitle",
        Family::Archive => "archive",
        Family::Font => "font",
        Family::Model => "model",
    }
}

#[derive(Clone, Copy)]
pub(super) enum ImageIndexUnit {
    Frame,
    Page,
    Slide,
    Member,
}

impl ImageIndexUnit {
    pub(super) fn for_path(path: &str) -> Self {
        match InputFormat::from_path(Path::new(path)) {
            Ok(InputFormat::Tiff) => Self::Page,
            Ok(InputFormat::Pptx | InputFormat::Odp) => Self::Slide,
            Ok(InputFormat::Ttc | InputFormat::Otc) => Self::Member,
            _ => Self::Frame,
        }
    }

    pub(super) fn tag(self) -> &'static str {
        match self {
            Self::Frame => "frame",
            Self::Page => "page",
            Self::Slide => "slide",
            Self::Member => "member",
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Frame => "Frame",
            Self::Page => "Page",
            Self::Slide => "Slide",
            Self::Member => "Member",
        }
    }

    pub(super) fn count_label(self, count: usize) -> &'static str {
        match (self, count == 1) {
            (Self::Frame, true) => "frame",
            (Self::Frame, false) => "frames",
            (Self::Page, true) => "page",
            (Self::Page, false) => "pages",
            (Self::Slide, true) => "slide",
            (Self::Slide, false) => "slides",
            (Self::Member, true) => "member",
            (Self::Member, false) => "members",
        }
    }
}

pub(super) fn needs_memory_text(path: &str, detail: &Detail) -> String {
    match detail {
        Detail::Ours(ours)
            if matches!(
                **ours,
                Ours::ImageTooWide { .. } | Ours::ImageTooTall { .. }
            ) =>
        {
            format!("'{path}' is {detail}")
        }
        Detail::Ours(ours) if matches!(**ours, Ours::ExcelSheetExtentTooBig { .. }) => {
            format!("'{path}' has {detail}")
        }
        _ => format!("'{path}' needs more memory to convert than is safe to use — {detail}"),
    }
}
