use std::path::Path;

use iqleb_image::FrameLayout;

use crate::format::{Family, InputFormat, OutputFormat};
use crate::IqlebError;

pub const MAX_FANOUT_OUTPUTS: usize = 10_000;
pub const MAX_FANOUT_OUTPUT_BYTES: u64 = 32 * 1024 * 1024 * 1024;

const BMP_HEADER_BYTES: u64 = 54;
const BMP_ALPHA_HEADER_BYTES: u64 = 122;
const BMP_GREY_HEADER_BYTES: u64 = 1078;

pub fn pdf_selects_tables(to: OutputFormat) -> bool {
    matches!(
        to,
        OutputFormat::Csv
            | OutputFormat::Tsv
            | OutputFormat::Psv
            | OutputFormat::Json
            | OutputFormat::Jsonl
            | OutputFormat::Parquet
            | OutputFormat::Arrow
            | OutputFormat::Ods
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FanoutPart {
    Frame,
    Member,
    Message,
    Page,
    Sheet,
    Table,
    Slide,
}

impl FanoutPart {
    pub fn for_format(format: InputFormat) -> Self {
        match format {
            InputFormat::Tiff => Self::Page,
            InputFormat::Ttc | InputFormat::Otc => Self::Member,
            InputFormat::Mbox => Self::Message,
            InputFormat::Pptx | InputFormat::Odp => Self::Slide,
            InputFormat::Sqlite
            | InputFormat::Icalendar
            | InputFormat::Xpt
            | InputFormat::Xml
            | InputFormat::HtmlTables
            | InputFormat::Pdf
            | InputFormat::Gpx
            | InputFormat::Geopackage => Self::Table,
            _ if format.family() == Family::Image => Self::Frame,
            _ => Self::Sheet,
        }
    }

    pub fn tag(self) -> &'static str {
        match self {
            Self::Frame => "frame",
            Self::Member => "member",
            Self::Message => "message",
            Self::Page => "page",
            Self::Sheet => "sheet",
            Self::Table => "table",
            Self::Slide => "slide",
        }
    }

    pub fn plural(self) -> &'static str {
        match self {
            Self::Frame => "frames",
            Self::Member => "members",
            Self::Message => "messages",
            Self::Page => "pages",
            Self::Sheet => "sheets",
            Self::Table => "tables",
            Self::Slide => "slides",
        }
    }

    pub fn flag(self) -> &'static str {
        match self {
            Self::Frame | Self::Member | Self::Page | Self::Slide => "--page",
            Self::Message => "--message",
            Self::Sheet => "--sheet",
            Self::Table => "--table",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FanoutRefusal {
    pub count: usize,
    pub ceiling: usize,
    pub part: FanoutPart,
}

pub(crate) fn fanout_ceiling() -> usize {
    #[cfg(debug_assertions)]
    if let Some(limit) = std::env::var("IQLEB_FANOUT_TEST_MAX_OUTPUTS")
        .ok()
        .and_then(|limit| limit.parse().ok())
    {
        return limit;
    }
    MAX_FANOUT_OUTPUTS
}

pub fn check_fanout_size(count: usize, part: FanoutPart) -> Result<(), FanoutRefusal> {
    let ceiling = fanout_ceiling();
    if count <= ceiling {
        return Ok(());
    }
    Err(FanoutRefusal {
        count,
        ceiling,
        part,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FanoutBytesRefusal {
    pub bytes: u64,
    pub ceiling: u64,
}

pub(crate) fn fanout_byte_ceiling() -> u64 {
    #[cfg(debug_assertions)]
    if let Some(limit) = std::env::var("IQLEB_FANOUT_TEST_MAX_OUTPUT_BYTES")
        .ok()
        .and_then(|limit| limit.parse().ok())
    {
        return limit;
    }
    MAX_FANOUT_OUTPUT_BYTES
}

fn frame_bytes(layout: &FrameLayout, to: OutputFormat) -> Option<u64> {
    one_frame_bytes(layout, to)?.checked_mul(layout.frames)
}

fn one_frame_bytes(layout: &FrameLayout, to: OutputFormat) -> Option<u64> {
    let width = u64::from(layout.width);
    let height = u64::from(layout.height);
    let channels = u64::from(layout.channels);
    if to != OutputFormat::Bmp {
        return width
            .checked_mul(height)?
            .checked_mul(channels)?
            .checked_mul(u64::from(layout.sample_bytes));
    }
    let (written, header) = match channels {
        1 => (1, BMP_GREY_HEADER_BYTES),
        2 | 4 => (4, BMP_ALPHA_HEADER_BYTES),
        _ => (3, BMP_HEADER_BYTES),
    };
    let row = width.checked_mul(written)?.checked_next_multiple_of(4)?;
    row.checked_mul(height)?.checked_add(header)
}

pub fn planned_fanout_bytes(layouts: &[FrameLayout], to: OutputFormat) -> u64 {
    layouts
        .iter()
        .try_fold(0u64, |total, layout| {
            total.checked_add(frame_bytes(layout, to)?)
        })
        .unwrap_or(u64::MAX)
}

pub fn check_fanout_layouts(
    layouts: &[FrameLayout],
    to: OutputFormat,
    ceiling: u64,
) -> Result<(), FanoutBytesRefusal> {
    let bytes = planned_fanout_bytes(layouts, to);
    if bytes <= ceiling {
        return Ok(());
    }
    Err(FanoutBytesRefusal { bytes, ceiling })
}

pub fn check_fanout_bytes(
    input: &Path,
    to: OutputFormat,
) -> Result<Result<(), FanoutBytesRefusal>, IqlebError> {
    Ok(check_fanout_layouts(
        &iqleb_image::frame_layouts(input).map_err(|e| crate::image::map_error(input, input, e))?,
        to,
        fanout_byte_ceiling(),
    ))
}

pub fn check_deck_fanout_bytes(
    plan: &crate::DeckPlan,
    to: OutputFormat,
) -> Result<(), FanoutBytesRefusal> {
    check_fanout_layouts(&plan.layouts, to, fanout_byte_ceiling())
}

pub fn fanout_bytes_message(
    input: &Path,
    count: usize,
    part: FanoutPart,
    refusal: &FanoutBytesRefusal,
) -> String {
    let flag = part.flag();
    let noun = if count == 1 {
        part.tag()
    } else {
        part.plural()
    };
    format!(
        "'{}' has {} {noun} that would write about {} — more than the {} one run writes. Convert one {} at a time ({flag} N instead of {flag} all on the command line).",
        input.display(),
        crate::read::dimensions::group_digits(count as u64),
        crate::read::guard::human_bytes(refusal.bytes),
        crate::read::guard::human_bytes(refusal.ceiling),
        part.tag()
    )
}
