use std::io::{BufWriter, Write};
use std::path::Path;

use crate::cancel::{self, ConversionCancellation};
use crate::convert::TempOutput;
use crate::image_pdf::{map_io, PdfPageOptions};
use crate::progress::Progress;
use crate::{Detail, IqlebError, Note, NoteDetail, NoteKind, Ours};

use emit::{Emitter, Missing, LISTED_MISSING};

pub(crate) mod emit;
mod fonts;
mod layout;
mod shape;
mod values;

pub(crate) struct Limits {
    pub(crate) text_bytes: u64,
    pub(crate) cell_chars: usize,
    pub(crate) glyphs: u64,
    pub(crate) pages: usize,
}

pub const MAX_TABLE_PDF_PAGES: usize = 5_000;

pub(crate) const LIMITS: Limits = Limits {
    text_bytes: 16 * 1024 * 1024,
    cell_chars: 1_000_000,
    glyphs: 8_000_000,
    pages: MAX_TABLE_PDF_PAGES,
};

pub(crate) struct TablePdf {
    pub(crate) temp: TempOutput,
    pub(crate) pages: usize,
    pub(crate) notes: Vec<Note>,
}

pub(crate) fn too_many_pages(output: &Path, limits: &Limits) -> IqlebError {
    IqlebError::WriteFailed {
        path: output.display().to_string(),
        detail: Detail::ours(Ours::PdfTooManyPages {
            limit: crate::read::dimensions::group_digits(limits.pages as u64),
        }),
    }
}

pub(crate) struct Section<'a> {
    pub(crate) heading: Option<&'a str>,
    pub(crate) values: &'a Path,
    pub(crate) right_to_left: bool,
}

fn plan_sections(
    sections: &[Section],
    output: &Path,
    page: PdfPageOptions,
    cancellation: &ConversionCancellation,
    limits: &Limits,
) -> Result<Vec<(values::Table, layout::Plan)>, IqlebError> {
    let (mut used, mut spent) = (0, layout::Spent::default());
    sections
        .iter()
        .map(|section| {
            let table = values::read(section.values, output, limits, &mut used)?;
            let plan = layout::plan(
                &table,
                page,
                section,
                output,
                cancellation,
                limits,
                &mut spent,
            )?;
            Ok((table, plan))
        })
        .collect()
}

pub(crate) fn count_pages(
    sections: &[Section],
    output: &Path,
    page: PdfPageOptions,
    cancellation: &ConversionCancellation,
    limits: &Limits,
) -> Result<usize, IqlebError> {
    let planned = plan_sections(sections, output, page, cancellation, limits)?;
    Ok(planned.iter().map(|(_, plan)| plan.pages.len()).sum())
}

pub(crate) fn write(
    sections: &[Section],
    output: &Path,
    page: PdfPageOptions,
    cancellation: &ConversionCancellation,
    limits: &Limits,
    progress: &mut dyn FnMut(Progress),
) -> Result<TablePdf, IqlebError> {
    let planned = plan_sections(sections, output, page, cancellation, limits)?;
    let total: usize = planned.iter().map(|(_, plan)| plan.pages.len()).sum();
    let temp = TempOutput::reserve(output).map_err(|e| IqlebError::write_error(output, e))?;
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(temp.path())
        .map_err(|e| IqlebError::write_foreign(output, e))?;
    let mut emitter = Emitter::new(BufWriter::new(file)).map_err(|e| map_io(output, output, e))?;
    let mut written = 0u64;
    for (table, plan) in &planned {
        for page in &plan.pages {
            cancellation.checkpoint(output, cancel::ENCODE)?;
            emitter
                .page(table, plan, page)
                .map_err(|e| map_io(output, output, e))?;
            written += 1;
            progress(Progress::pages(written, total as u64));
        }
    }
    let (mut writer, missing) = emitter
        .finish(&|| cancellation.is_cancelled())
        .map_err(|e| map_io(output, output, e))?;
    writer
        .flush()
        .map_err(|e| IqlebError::write_foreign(output, e))?;
    Ok(TablePdf {
        temp,
        pages: total,
        notes: missing_note(missing).into_iter().collect(),
    })
}

fn missing_note(missing: Missing) -> Option<Note> {
    if missing.count == 0 {
        return None;
    }
    let listed: Vec<String> = missing
        .first
        .iter()
        .map(|(c, page)| format!("U+{:04X} on page {page}", u32::from(*c)))
        .collect();
    let more = if missing.count > LISTED_MISSING as u64 {
        format!("; the first {LISTED_MISSING} are")
    } else {
        String::new()
    };
    let reason = if missing.outside_cjk == 0 {
        "no glyph because Chinese, Japanese and Korean are not included in the bundled fonts and"
    } else {
        "no glyph in the bundled fonts and"
    };
    Some(Note::new(
        format!(
            "{} {} {reason} {} as a box{more}: {}.",
            crate::read::dimensions::group_digits(missing.count),
            if missing.count == 1 {
                "character has"
            } else {
                "characters have"
            },
            if missing.count == 1 {
                "prints"
            } else {
                "print"
            },
            listed.join(", ")
        ),
        NoteDetail {
            count: Some(missing.count),
            ..NoteDetail::new(NoteKind::MissingGlyphs)
        },
    ))
}

#[cfg(test)]
mod tests;
