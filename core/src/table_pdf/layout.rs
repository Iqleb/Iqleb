use std::ops::Range;
use std::path::Path;

use super::shape::Cell;
use super::values::Table;
use super::{Limits, Section};
use crate::cancel::{self, ConversionCancellation};
use crate::image_pdf::{PdfOrientation, PdfPageOptions, PdfPageSize};
use crate::{Detail, IqlebError, Ours};

pub(crate) const MAX_COLUMN_POINTS: f32 = 216.0;

pub(super) const FONT_SIZE: f32 = 9.0;
pub(super) const LINE_HEIGHT: f32 = 13.0;
pub(super) const BASELINE: f32 = 10.0;
pub(super) const PAD_X: f32 = 3.0;
pub(super) const PAD_Y: f32 = 2.0;
const MIN_COLUMN_POINTS: f32 = 18.0;

const A4: (f32, f32) = (595.2756, 841.8898);
const LETTER: (f32, f32) = (612.0, 792.0);

pub(super) struct Page {
    pub(super) band: usize,
    pub(super) rows: Range<usize>,
    pub(super) header: bool,
}

#[derive(Default)]
pub(crate) struct Spent {
    pub(crate) glyphs: u64,
    pub(crate) pages: usize,
}

pub(super) struct Heading {
    pub(super) text: String,
    pub(super) height: f32,
}

pub(super) struct Plan {
    pub(super) width: f32,
    pub(super) height: f32,
    pub(super) margin: f32,
    pub(super) right_to_left: bool,
    pub(super) columns: Vec<f32>,
    pub(super) bands: Vec<Range<usize>>,
    pub(super) pages: Vec<Page>,
    pub(super) heading: Option<Heading>,
    lines: Vec<u32>,
    table_columns: usize,
}

impl Plan {
    pub(super) fn heading_height(&self) -> f32 {
        self.heading.as_ref().map_or(0.0, |heading| heading.height)
    }

    pub(super) fn row_height(&self, row: usize, band: &Range<usize>) -> f32 {
        let lines = band
            .clone()
            .map(|column| self.lines[row * self.table_columns + column])
            .max()
            .unwrap_or(1);
        2.0 * PAD_Y + lines as f32 * LINE_HEIGHT
    }
}

pub(super) fn text_width(column: f32) -> f32 {
    (column - 2.0 * PAD_X) * 1000.0 / FONT_SIZE
}

pub(super) fn plan(
    table: &Table,
    page: PdfPageOptions,
    section: &Section,
    output: &Path,
    cancellation: &ConversionCancellation,
    limits: &Limits,
    spent: &mut Spent,
) -> Result<Plan, IqlebError> {
    let refuse = |detail| IqlebError::WriteFailed {
        path: output.display().to_string(),
        detail: Detail::ours(detail),
    };
    let (rows, table_columns) = (table.rows(), table.columns());
    let mut columns = vec![MIN_COLUMN_POINTS; table_columns];
    for row in 0..rows {
        cancellation.checkpoint(output, cancel::PLANNING)?;
        for (column, width) in columns.iter_mut().enumerate() {
            let cell = Cell::new(table.cell(row, column));
            for line in cell.lines(f32::INFINITY, &mut spent.glyphs) {
                let natural = line.width * FONT_SIZE / 1000.0 + 2.0 * PAD_X;
                *width = width.max(natural.min(MAX_COLUMN_POINTS));
            }
        }
        if spent.glyphs > limits.glyphs {
            return Err(refuse(Ours::TablePdfGlyphLimit {
                limit: crate::read::dimensions::group_digits(limits.glyphs),
            }));
        }
    }
    let mut lines = Vec::new();
    for row in 0..rows {
        cancellation.checkpoint(output, cancel::PLANNING)?;
        for (column, &width) in columns.iter().enumerate() {
            let cell = Cell::new(table.cell(row, column));
            let count = cell.lines(text_width(width), &mut 0).len().max(1);
            lines.push(u32::try_from(count).unwrap_or(u32::MAX));
        }
    }
    let margin = page.margin_points() as f32;
    let page_size = match page.page_size() {
        PdfPageSize::Letter => LETTER,
        PdfPageSize::A4 | PdfPageSize::Original => A4,
    };
    let (width, height) = match page.orientation() {
        PdfOrientation::Auto => orientation(columns.iter().sum(), page_size, margin),
        PdfOrientation::Portrait => (page_size.0, page_size.1),
        PdfOrientation::Landscape => (page_size.1, page_size.0),
    };
    let right_to_left = section.right_to_left;
    let heading = section.heading.map(|text| {
        let lines = Cell::new(text)
            .lines(text_width(width - 2.0 * margin), &mut 0)
            .len()
            .max(1);
        Heading {
            text: text.to_string(),
            height: 2.0 * PAD_Y + lines as f32 * LINE_HEIGHT,
        }
    });
    let mut plan = Plan {
        width,
        height,
        margin,
        right_to_left,
        bands: bands(&columns, width - 2.0 * margin),
        columns,
        pages: Vec::new(),
        heading,
        lines,
        table_columns,
    };
    let room = height - 2.0 * margin - plan.heading_height();
    let mut pages = Vec::new();
    for (index, band) in plan.bands.iter().enumerate() {
        let heights: Vec<f32> = (1..rows).map(|row| plan.row_height(row, band)).collect();
        let ranges = paginate(
            plan.row_height(0, band),
            &heights,
            room,
            page.repeat_header(),
        )
        .map_err(|row| refuse(Ours::TablePdfRowTooTall { row: row + 1 }))?;
        if spent.pages + pages.len() + ranges.len() > limits.pages {
            return Err(super::too_many_pages(output, limits));
        }
        pages.extend(ranges.into_iter().enumerate().map(|(number, rows)| Page {
            band: index,
            rows,
            header: number == 0 || page.repeat_header(),
        }));
    }
    if pages.is_empty() {
        pages.push(Page {
            band: 0,
            rows: 0..0,
            header: true,
        });
    }
    spent.pages += pages.len();
    plan.pages = pages;
    Ok(plan)
}

pub(super) fn orientation(total: f32, (short, long): (f32, f32), margin: f32) -> (f32, f32) {
    if total > short - 2.0 * margin {
        (long, short)
    } else {
        (short, long)
    }
}

pub(super) fn bands(columns: &[f32], room: f32) -> Vec<Range<usize>> {
    let mut bands: Vec<Range<usize>> = Vec::new();
    let mut used = 0.0;
    for (column, &width) in columns.iter().enumerate() {
        match bands.last_mut() {
            Some(band) if used + width <= room => band.end = column + 1,
            _ => {
                bands.push(column..column + 1);
                used = 0.0;
            }
        }
        used += width;
    }
    bands
}

pub(super) fn paginate(
    header: f32,
    heights: &[f32],
    room: f32,
    repeat: bool,
) -> Result<Vec<Range<usize>>, usize> {
    if header > room {
        return Err(0);
    }
    let carried = if repeat { header } else { 0.0 };
    let mut pages = Vec::new();
    let mut start = 1;
    let mut used = header;
    for (index, &height) in heights.iter().enumerate() {
        let row = index + 1;
        if carried + height > room {
            return Err(row);
        }
        if used + height > room {
            pages.push(start..row);
            start = row;
            used = carried;
        }
        used += height;
    }
    pages.push(start..heights.len() + 1);
    Ok(pages)
}
