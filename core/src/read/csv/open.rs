use arrow::datatypes::{DataType, Field, Schema, SchemaRef};
use std::collections::HashSet;
use std::io::BufRead;
use std::path::Path;
use std::sync::{Arc, Mutex};

use super::super::encoding::csv_read_error;
use super::super::{
    open_text, text_parallel, transcodes, BatchSource, TextInput, INFER_SAMPLE_ROWS,
};
use super::columns::{declared_types, normalize_inferred};
use super::contains;
use super::dialect::{arrow_format, declared_delimiter, delimited, skip_directive};
use super::errors::{comma_guess_error, ragged_at_file_line, ragged_row_error};
use super::header::admit_header_columns;
use super::late::LateScan;
use super::padding::QuotedPadding;
use super::precision::{delivered, tallies};
use super::quotes::{QuoteCheck, QuoteTrip};
use super::reader::{decode_range, UTF8_BOM};
use super::sampled::refine_sampled_types;
use super::sequential::{plain_workers, Sequential};
use super::title::{padded_title_note, title_refusal};
#[cfg(test)]
use super::OPENS;
use crate::format::{CsvOptions, InputFormat};
use crate::note::Note;
use crate::types::{check_duplicate_columns, UiType};
use crate::{Detail, IqlebError, Ours};

pub(crate) fn open(
    path: &Path,
    format: InputFormat,
    csv: &CsvOptions,
    force_string: &[String],
) -> Result<BatchSource, IqlebError> {
    let guessed = format == InputFormat::Txt
        && csv.delimiter.is_none()
        && crate::sniff::sniff_file(path, None, csv).ok()
            == Some(crate::sniff::TxtSniff::NotDelimited);
    if !guessed {
        return open_delimited(path, format, csv, force_string, None);
    }
    let owned = path.to_path_buf();
    let mut source = open_delimited(path, format, csv, force_string, None)
        .map_err(|e| comma_guess_error(&owned, e))?;
    let batches = source.batches;
    source.batches = Box::new(batches.map(move |b| b.map_err(|e| comma_guess_error(&owned, e))));
    Ok(source)
}

pub(super) fn open_delimited(
    path: &Path,
    format: InputFormat,
    csv: &CsvOptions,
    force_string: &[String],
    scan: Option<&Arc<Mutex<LateScan>>>,
) -> Result<BatchSource, IqlebError> {
    #[cfg(test)]
    OPENS.set(OPENS.get() + 1);
    let stamp = text_parallel::stamp(path)?;
    let directive = crate::sniff::sep_directive(path, csv)?;
    let directive_len = directive.as_ref().map_or(0, |d| d.len);
    let delimiter = declared_delimiter(path, format, csv, directive.as_ref())?;
    let arrow_format = arrow_format(csv, delimiter)?;

    admit_header_columns(path, csv, delimiter, directive_len)?;

    let quotes = QuoteTrip::after_directive(directive_len);
    let padding = QuotedPadding::new(path, csv, delimiter, directive_len);
    let TextInput {
        reader: mut inference,
        trip,
    } = skip_directive(open_text(path, delimited(path, csv))?, directive_len, path)?;
    let second_mark = csv.has_header
        && inference
            .fill_buf()
            .map_err(|e| trip.promote(IqlebError::io(path, e)))?
            .starts_with(UTF8_BOM);
    let (inferred, _sampled) = arrow_format
        .infer_schema(
            QuoteCheck::new(inference, csv, delimiter, &quotes),
            Some(INFER_SAMPLE_ROWS),
        )
        .map_err(|e| match e {
            arrow::error::ArrowError::CsvError(msg) if msg.contains("empty") => {
                IqlebError::EmptyInput {
                    path: path.display().to_string(),
                    detail: Detail::None,
                }
            }
            arrow::error::ArrowError::CsvError(msg) if msg.contains("unequal lengths") => {
                title_refusal(path, format, csv, delimiter, directive_len)
                    .or_else(|| {
                        ragged_row_error(path, format, csv, delimiter, &arrow_format, directive_len)
                    })
                    .unwrap_or_else(|| {
                        csv_read_error(path, arrow::error::ArrowError::CsvError(msg))
                    })
            }
            other => csv_read_error(path, other),
        })
        .map_err(|e| trip.promote(quotes.promote(path, format, 0, e)))?;

    if inferred.fields().is_empty() {
        return Err(IqlebError::EmptyInput {
            path: path.display().to_string(),
            detail: Detail::ours(Ours::NoHeaderRow),
        });
    }

    if inferred.fields().len() == 1 {
        if let Some(refusal) = title_refusal(path, format, csv, delimiter, directive_len) {
            return Err(refusal);
        }
    }

    let padded_header = inferred.fields().len() >= 2
        && inferred
            .fields()
            .iter()
            .enumerate()
            .all(|(i, f)| (i == 0) != f.name().is_empty());

    let inferred = Schema::new(
        inferred
            .fields()
            .iter()
            .enumerate()
            .map(|(i, f)| match f.name().trim() {
                _ if i == 0 && second_mark => f
                    .as_ref()
                    .clone()
                    .with_name(format!("\u{feff}{}", f.name())),
                "" => f.as_ref().clone().with_name(format!("column_{}", i + 1)),
                _ => f.as_ref().clone(),
            })
            .collect::<Vec<_>>(),
    );

    check_duplicate_columns(inferred.fields().iter().map(|f| f.name().as_str()))?;
    let declared = declared_types(path, csv, &inferred)?;

    let mut ui_types: Vec<UiType> = if csv.all_strings {
        vec![UiType::String; inferred.fields().len()]
    } else {
        inferred
            .fields()
            .iter()
            .map(|f| normalize_inferred(f.data_type()))
            .collect()
    };

    let marker_notes = if csv.all_strings {
        Vec::new()
    } else {
        refine_sampled_types(
            path,
            csv,
            &arrow_format,
            &inferred,
            &mut ui_types,
            (format, delimiter, &quotes, &padding),
            directive_len,
        )?
    };

    for (ui, declared) in ui_types.iter_mut().zip(&declared) {
        *ui = declared.unwrap_or(*ui);
    }

    if !force_string.is_empty() {
        let forced: HashSet<&str> = force_string.iter().map(String::as_str).collect();
        for (i, field) in inferred.fields().iter().enumerate() {
            if contains(&forced, &field.name().as_str()) {
                ui_types[i] = UiType::String;
            }
        }
    }

    let schema: SchemaRef = Arc::new(Schema::new(
        inferred
            .fields()
            .iter()
            .zip(&ui_types)
            .map(|(f, ui)| Field::new(f.name(), ui.arrow_type(), true))
            .collect::<Vec<_>>(),
    ));

    let precision = tallies(&schema);
    let holds =
        |wanted: fn(&DataType) -> bool| schema.fields().iter().any(|f| wanted(f.data_type()));
    let [(_, digits), (_, zones)] = &precision;
    let marker_notes = marker_notes
        .into_iter()
        .chain(
            padded_header
                .then(|| padded_title_note(path, format, csv, delimiter, directive_len))
                .flatten(),
        )
        .chain(holds(|t| t == &DataType::Float64).then(|| digits.pending()))
        .chain(holds(|t| matches!(t, DataType::Timestamp(..))).then(|| zones.pending()))
        .collect::<Vec<_>>();

    let chunk_plan = if scan.is_none()
        && text_parallel::chunks_hold_floor_rows(schema.fields().len())
        && text_parallel::chunks_decode_within_limit(&schema)
        && csv.has_default_record_boundaries()
        && csv.fixed_widths.is_none()
        && !transcodes(path, csv.input_encoding(path))
    {
        text_parallel::plan_after(path, csv.has_header, Some(delimiter), directive_len)
            .map_err(|e| IqlebError::io(path, e))?
    } else {
        None
    };
    text_parallel::ensure_unchanged(path, &stamp)?;
    if let Some(chunk_plan) = chunk_plan {
        let path_owned = path.to_path_buf();
        let schema_for_chunks = schema.clone();
        let padding_for_chunks = padding.clone();
        let csv_for_chunks = csv.clone();
        let (batches, bytes_read) = text_parallel::run_chunks(chunk_plan, move |range, reader| {
            decode_range(
                &path_owned,
                format,
                (&schema_for_chunks, &padding_for_chunks),
                delimiter,
                range,
                reader,
            )
            .into_iter()
            .map(|decoded| {
                decoded.map_err(|e| ragged_at_file_line(&path_owned, format, &csv_for_chunks, e))
            })
            .collect()
        });
        let batch_schema = schema.clone();
        let batches = Box::new(
            batches
                .map(move |batch| batch.map(|batch| delivered(batch, &batch_schema, &precision))),
        );
        return Ok(BatchSource::streamed(
            schema,
            Note::combine(marker_notes),
            batches,
            bytes_read,
        ));
    }

    let sequential = Sequential {
        path: path.to_path_buf(),
        format,
        csv: csv.clone(),
        schema: schema.clone(),
        delimiter,
        directive_len,
        arrow_format,
        quotes,
        padding,
        precision,
        scan: scan.cloned(),
    };
    let (batches, bytes_read) = match plain_workers(scan.is_some(), csv, &schema) {
        Some(workers) => sequential.plain(workers, stamp)?,
        None => sequential.batches(0)?,
    };
    Ok(BatchSource::streamed(
        schema,
        Note::combine(marker_notes),
        batches,
        bytes_read,
    ))
}
