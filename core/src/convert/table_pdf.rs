use std::path::{Path, PathBuf};

use super::guarded::convert_recovering;
use super::{output_len, ConvertOptions, ConvertReport, OnExisting};
use super::{DocumentConversionFidelity, DocumentConversionReport};
use crate::cancel::{self, ConversionCancellation};
use crate::detail::Ours;
use crate::document_security::PrivateStaging;
use crate::format::{DelimitedOutputOptions, InputFormat, OutputFormat, Sheet, SheetSelector};
use crate::note::{listed, quoted, split_notes};
use crate::progress::Progress;
use crate::read::dimensions::group_digits;
use crate::table_pdf::{Section, LIMITS};
use crate::{Detail, IqlebError, Note, NoteDetail, NoteKind};

struct Staged {
    headings: Vec<Option<String>>,
    values: Vec<PathBuf>,
    right_to_left: Vec<bool>,
    rows: u64,
    notes: Vec<Note>,
}

impl Staged {
    fn sections(&self) -> Vec<Section<'_>> {
        self.headings
            .iter()
            .zip(&self.values)
            .zip(&self.right_to_left)
            .map(|((heading, values), &right_to_left)| Section {
                heading: heading.as_deref(),
                values,
                right_to_left,
            })
            .collect()
    }
}

fn is_blank_sheet(error: &IqlebError) -> bool {
    matches!(
        error,
        IqlebError::EmptyInput { detail: Detail::Ours(ours), .. }
            if matches!(**ours, Ours::SheetIsEmpty { .. })
    )
}

fn blank_sheets_note(names: Vec<String>) -> Note {
    let (sheets, hold) = if names.len() == 1 {
        ("sheet", "that holds")
    } else {
        ("sheets", "that hold")
    };
    Note::new(
        format!(
            "Left out {} {sheets} {hold} no values: {}.",
            group_digits(names.len() as u64),
            listed(names.iter().map(|name| quoted(name)), ", ")
        ),
        NoteDetail {
            count: Some(names.len() as u64),
            columns: names,
            ..NoteDetail::new(NoteKind::EmptySheetsSkipped)
        },
    )
}

fn combined_sheets(
    input: &Path,
    format: InputFormat,
    options: &ConvertOptions,
    output: &Path,
) -> Result<Option<Vec<String>>, IqlebError> {
    if !matches!(options.sheet, Some(SheetSelector::All)) || !format.has_sheets() {
        return Ok(None);
    }
    let sheets = crate::sheets(input)?;
    if let Some(error) = crate::no_cell_sheets_error(input, &sheets) {
        return Err(error);
    }
    let names: Vec<String> = sheets
        .into_iter()
        .filter(|sheet: &Sheet| sheet.kind.holds_cells())
        .map(|sheet| sheet.name)
        .collect();
    if names.len() > LIMITS.pages {
        return Err(crate::table_pdf::too_many_pages(output, &LIMITS));
    }
    Ok(Some(names).filter(|names| !names.is_empty()))
}

#[allow(clippy::too_many_arguments)]
fn stage(
    input: &Path,
    output: &Path,
    format: InputFormat,
    options: &ConvertOptions,
    input_bytes: u64,
    staging: &Path,
    cancellation: &ConversionCancellation,
    progress: &mut dyn FnMut(Progress),
) -> Result<Staged, IqlebError> {
    let export = ConvertOptions {
        to: OutputFormat::Csv,
        delimited: DelimitedOutputOptions::default(),
        fail_on_loss: false,
        verify_values: false,
        ..options.clone()
    };
    let names = combined_sheets(input, format, options, output)?;
    let parts: Vec<(Option<String>, ConvertOptions)> = match names {
        Some(names) => names
            .into_iter()
            .map(|name| {
                let sheet = Some(SheetSelector::Name(name.clone()));
                (
                    Some(name),
                    ConvertOptions {
                        sheet,
                        ..export.clone()
                    },
                )
            })
            .collect(),
        None => vec![(None, export)],
    };
    let mut staged = Staged {
        headings: Vec::new(),
        values: Vec::new(),
        right_to_left: Vec::new(),
        rows: 0,
        notes: Vec::new(),
    };
    let mut blank = Vec::new();
    let mut first_blank = None;
    for (index, (heading, part)) in parts.into_iter().enumerate() {
        let values = staging.join(format!("values-{index}.csv"));
        let written = match convert_recovering(
            input,
            &values,
            &part,
            OnExisting::Replace,
            format,
            input_bytes,
            cancellation,
            &mut *progress,
        ) {
            Err(error) if is_blank_sheet(&error) => {
                blank.extend(heading);
                first_blank.get_or_insert(error);
                continue;
            }
            written => written?,
        };
        staged.headings.push(heading);
        staged.values.push(values);
        staged.right_to_left.push(
            format.is_workbook()
                && crate::read::excel::direction::right_to_left(
                    input,
                    format,
                    part.sheet.as_ref(),
                )?,
        );
        staged.rows += written.rows;
        staged.notes.extend(written.notes);
    }
    if let Some(error) = first_blank {
        if staged.values.is_empty() {
            return Err(error);
        }
        staged.notes.push(blank_sheets_note(blank));
    }
    Ok(staged)
}

pub fn estimate_table_pdf_pages(
    input: &Path,
    options: &ConvertOptions,
    cancellation: &ConversionCancellation,
) -> Result<usize, IqlebError> {
    let format = InputFormat::from_path(input)?;
    let input_bytes = std::fs::metadata(input)
        .map_err(|e| IqlebError::io(input, e))?
        .len();
    let staging = PrivateStaging::new().map_err(|e| IqlebError::io(input, e))?;
    let staged = stage(
        input,
        input,
        format,
        options,
        input_bytes,
        staging.path(),
        cancellation,
        &mut |_| {},
    )?;
    crate::table_pdf::count_pages(
        &staged.sections(),
        input,
        options.pdf,
        cancellation,
        &LIMITS,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn convert_table_to_pdf(
    input: &Path,
    output: &Path,
    format: InputFormat,
    options: &ConvertOptions,
    on_existing: OnExisting,
    input_bytes: u64,
    cancellation: &ConversionCancellation,
    progress: &mut dyn FnMut(Progress),
) -> Result<ConvertReport, IqlebError> {
    if options.verify_values {
        return Err(IqlebError::write_output_refused(
            output,
            "verification is not available for PDF output",
        ));
    }
    let staging = PrivateStaging::new().map_err(|e| IqlebError::write_foreign(output, e))?;
    let staged = stage(
        input,
        output,
        format,
        options,
        input_bytes,
        staging.path(),
        cancellation,
        &mut *progress,
    )?;
    let pdf = crate::table_pdf::write(
        &staged.sections(),
        output,
        options.pdf,
        cancellation,
        &LIMITS,
        progress,
    )?;
    let (rows, mut notes) = (staged.rows, staged.notes);
    notes.extend(pdf.notes);
    let notes = crate::note::settle(notes);
    if options.fail_on_loss {
        crate::note::refuse_loss(&notes, output)?;
    }
    cancellation.checkpoint(output, cancel::COMMIT)?;
    pdf.temp.commit_with(output, on_existing)?;
    let output_bytes = output_len(output)?;
    let (notes, note_details) = split_notes(notes);
    Ok(ConvertReport {
        sheets: Vec::new(),
        rows,
        input_bytes,
        output_bytes,
        notes,
        note_details,
        document: Some(DocumentConversionReport {
            pages: Some(pdf.pages),
            fallback_pages: 0,
            fidelity: DocumentConversionFidelity::TablePages,
            diagnostics: Vec::new(),
        }),
        verification: None,
        image: None,
    })
}
