use std::path::Path;
use std::sync::Arc;

use arrow::array::{ArrayRef, StringArray};
use arrow::datatypes::{DataType, Field, Schema};
use arrow::record_batch::RecordBatch;

use crate::cancel::{self, ConversionCancellation};
use crate::format::{InputFormat, OutputFormat, Sheet, SheetKind};
use crate::note::{Note, NoteDetail, NoteKind};
use crate::progress::Progress;
use crate::read::sqlite::resolve_table;
use crate::read::BatchSource;
use crate::rich_content::{
    extract_pdf_tables, PdfReadError, PdfTable, PdfTables, PdfTablesError, TableConfidence,
    TextDirection,
};
use crate::write::ods;
use crate::write::xlsx_sheets::{self, TextSheet};
use crate::write::Destination;
use crate::IqlebError;

use super::entry::plain_report;
use super::{
    check_output_compression, check_output_is_not_input, output_len, preflight_output_directory,
    run, ConvertOptions, ConvertReport, OnExisting, TempOutput,
};

pub(crate) fn pdf_table_sheets(input: &Path) -> Result<Vec<Sheet>, IqlebError> {
    let extracted = extract_pdf_tables(input, &ConversionCancellation::new())
        .map_err(|error| map_error(input, error))?;
    Ok(extracted
        .tables
        .into_iter()
        .map(|table| Sheet {
            name: table.sheet,
            kind: SheetKind::Worksheet,
            hidden: false,
        })
        .collect())
}

pub(super) fn run_pdf_to_table(
    input: &Path,
    output: &Path,
    options: &ConvertOptions,
    on_existing: OnExisting,
    cancellation: &ConversionCancellation,
    progress: impl FnMut(Progress),
) -> Result<run::Written, IqlebError> {
    let extracted =
        extract_pdf_tables(input, cancellation).map_err(|error| map_error(input, error))?;
    let names: Vec<String> = extracted
        .tables
        .iter()
        .map(|table| table.sheet.clone())
        .collect();
    if options.to == OutputFormat::Ods && options.sheet.is_none() {
        return write_workbook(
            input,
            output,
            options.to,
            &extracted,
            on_existing,
            cancellation,
            progress,
        );
    }
    let chosen = resolve_table(&names, options.sheet.as_ref())?;
    let table = extracted
        .tables
        .iter()
        .find(|table| table.sheet == chosen)
        .expect("a resolved table is one of the extracted tables");
    let notes = table_notes(std::slice::from_ref(table), extracted.tables.len());
    let TextSheet { batch, .. } =
        sheet(table).map_err(|error| IqlebError::write_foreign(output, error))?;
    let rows = batch.num_rows() as u64;
    let source = BatchSource {
        schema: batch.schema(),
        total_rows: Some(rows),
        bytes_read: None,
        batches: Box::new(std::iter::once(Ok(batch))),
        note: None,
        metadata_stats: None,
    };
    run::run_source(
        source,
        notes,
        (input, output, extracted.input_bytes, 0),
        (options, None),
        on_existing,
        cancellation,
        progress,
    )
}

pub(super) fn run_pdf_to_xlsx(
    input: &Path,
    output: &Path,
    on_existing: OnExisting,
    cancellation: &ConversionCancellation,
    progress: impl FnMut(Progress),
) -> Result<ConvertReport, IqlebError> {
    check_output_compression(output, OutputFormat::Xlsx)?;
    check_output_is_not_input(input, output, InputFormat::Pdf)?;
    preflight_output_directory(output)?;
    let extracted =
        extract_pdf_tables(input, cancellation).map_err(|error| map_error(input, error))?;
    let written = write_workbook(
        input,
        output,
        OutputFormat::Xlsx,
        &extracted,
        on_existing,
        cancellation,
        progress,
    )?;
    Ok(ConvertReport {
        rows: written.rows,
        ..plain_report(extracted.input_bytes, output_len(output)?, written.notes)
    })
}

fn write_workbook(
    input: &Path,
    output: &Path,
    to: OutputFormat,
    extracted: &PdfTables,
    on_existing: OnExisting,
    cancellation: &ConversionCancellation,
    mut progress: impl FnMut(Progress),
) -> Result<run::Written, IqlebError> {
    let sheets = extracted
        .tables
        .iter()
        .map(sheet)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| IqlebError::write_foreign(output, error))?;
    cancellation.checkpoint(input, cancel::PLANNING)?;
    let temp = TempOutput::reserve(output).map_err(|e| IqlebError::write_error(output, e))?;
    let destination = Destination {
        path: temp.path(),
        display: output,
    };
    if to == OutputFormat::Xlsx {
        xlsx_sheets::write(&sheets, input, destination, cancellation)?;
    } else {
        ods::write_text_sheets(&sheets, input, destination)?;
    }
    cancellation.checkpoint(output, cancel::COMMIT)?;
    temp.commit_with(output, on_existing)?;
    let rows = extracted
        .tables
        .iter()
        .map(|table| table.rows.len() as u64)
        .sum();
    progress(Progress {
        rows,
        bytes_read: Some(extracted.input_bytes),
        total_bytes: extracted.input_bytes,
        total_rows: Some(rows),
    });
    Ok(run::Written {
        rows,
        notes: table_notes(&extracted.tables, extracted.tables.len()),
        sheets: Vec::new(),
    })
}

fn sheet(table: &PdfTable) -> Result<TextSheet, arrow::error::ArrowError> {
    let width = table.rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut fields = Vec::new();
    let mut columns: Vec<ArrayRef> = Vec::new();
    for column in 0..width {
        fields.push(Field::new(format!("c{}", column + 1), DataType::Utf8, true));
        columns.push(Arc::new(StringArray::from_iter(
            table
                .rows
                .iter()
                .map(|row| row.get(column).map(String::as_str)),
        )));
    }
    let schema = Schema::new(fields);
    Ok(TextSheet {
        name: table.sheet.clone(),
        batch: RecordBatch::try_new(Arc::new(schema), columns)?,
    })
}

fn table_notes(tables: &[PdfTable], detected: usize) -> Vec<Note> {
    let ruled = tables.iter().filter(|table| table.ruled).count();
    let source = match ruled {
        0 => "alignment alone",
        all if all == tables.len() => "ruling lines",
        _ => "alignment and ruling lines",
    };
    let described: Vec<String> = tables
        .iter()
        .map(|table| {
            let columns = table.rows.first().map_or(0, Vec::len);
            let direction = match table.direction {
                TextDirection::LeftToRight => "left to right",
                TextDirection::RightToLeft => "right to left, columns in logical order",
            };
            let from = if table.ruled && ruled < tables.len() {
                ", from ruling lines"
            } else {
                ""
            };
            format!(
                "{} ({} rows, {columns} columns, {direction}, {} confidence{from})",
                table.sheet,
                table.rows.len(),
                table.confidence.label()
            )
        })
        .collect();
    let of_detected = if detected == tables.len() {
        String::new()
    } else {
        format!(
            " of {detected} detected (--table all writes one file per table on the command line)"
        )
    };
    let mut notes = vec![Note::new(
        format!(
            "Wrote {} table(s){of_detected} from {source}, cells as the extracted text: {}.",
            tables.len(),
            described.join("; ")
        ),
        NoteDetail {
            columns: tables.iter().map(|table| table.sheet.clone()).collect(),
            count: Some(tables.len() as u64),
            ..NoteDetail::new(NoteKind::PdfTablesDetected)
        },
    )];
    let low: Vec<(&PdfTable, &'static str)> = tables
        .iter()
        .filter_map(|table| match table.confidence {
            TableConfidence::Low(reason) => Some((table, reason.reason())),
            TableConfidence::High => None,
        })
        .collect();
    if !low.is_empty() {
        notes.push(Note::new(
            format!(
                "Low-confidence tables, written all the same: {}.",
                low.iter()
                    .map(|(table, reason)| format!("{} ({reason})", table.sheet))
                    .collect::<Vec<_>>()
                    .join("; ")
            ),
            NoteDetail {
                columns: low.iter().map(|(table, _)| table.sheet.clone()).collect(),
                count: Some(low.len() as u64),
                ..NoteDetail::new(NoteKind::PdfTablesLowConfidence)
            },
        ));
    }
    notes
}

fn map_error(input: &Path, error: PdfTablesError) -> IqlebError {
    match error {
        PdfTablesError::Pdf(PdfReadError::Io { path, source }) => IqlebError::Io { path, source },
        PdfTablesError::Pdf(PdfReadError::Refused {
            path,
            code,
            stage,
            message,
        }) => IqlebError::DocumentRefused {
            path,
            code,
            stage,
            message,
        },
        PdfTablesError::Refused {
            code,
            stage,
            message,
        } => IqlebError::DocumentRefused {
            path: input.display().to_string(),
            code,
            stage,
            message,
        },
    }
}
