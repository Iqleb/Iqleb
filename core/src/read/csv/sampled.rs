use arrow::array::Array;
use arrow::csv::reader::Format;
use arrow::csv::ReaderBuilder;
use arrow::datatypes::{DataType, Field, Schema};
use std::sync::Arc;

use super::super::encoding::csv_read_error;
use super::super::{open_text, TextInput, INFER_SAMPLE_ROWS};
use super::columns::declared_types;
use super::dialect::{delimited, skip_directive};
use super::errors::ragged_at_file_line;
use super::markers::MarkerScan;
use super::padding::QuotedPadding;
use super::quotes::{QuoteCheck, QuoteTrip};
use super::reader::{ByteBoundedReader, BATCH_BYTES};
use super::strict::{is_padded, rejects_sampled_value, strict_float, strict_int, strict_timestamp};
use crate::format::{CsvOptions, InputFormat};
use crate::note::{listed, quoted, Note, NoteDetail, NoteKind};
use crate::types::UiType;
use crate::IqlebError;
use std::path::Path;

pub(super) fn refine_sampled_types(
    path: &Path,
    csv: &CsvOptions,
    format: &Format,
    inferred: &Schema,
    ui_types: &mut [UiType],
    (input, delimiter, quotes, padding): (InputFormat, u8, &QuoteTrip, &QuotedPadding),
    directive_len: u64,
) -> Result<Vec<Note>, IqlebError> {
    let string_schema = Arc::new(Schema::new(
        inferred
            .fields()
            .iter()
            .map(|f| Field::new(f.name(), DataType::Utf8, true))
            .collect::<Vec<_>>(),
    ));
    let TextInput { reader: raw, trip } =
        skip_directive(open_text(path, delimited(path, csv))?, directive_len, path)?;
    let reader = ByteBoundedReader::new(
        {
            let string_schema = string_schema.clone();
            let format = format.clone();
            let has_header = csv.has_header;
            move |rows, first| {
                ReaderBuilder::new(string_schema.clone())
                    .with_format(format.clone().with_header(has_header && first))
                    .with_batch_size(rows)
                    .build_decoder()
            }
        },
        &string_schema,
        QuoteCheck::new(raw, csv, delimiter, quotes).lenient(csv.comment.is_none()),
        BATCH_BYTES,
    );

    let text_column: Vec<bool> = ui_types.iter().map(|ui| *ui == UiType::String).collect();
    let mut promotable = text_column.clone();
    let mut marker_scans = vec![MarkerScan::default(); ui_types.len()];
    let mut integral = vec![true; ui_types.len()];
    let mut stamped = vec![true; ui_types.len()];
    let mut seen = vec![false; ui_types.len()];
    let mut remaining = INFER_SAMPLE_ROWS;
    for batch in reader {
        let batch = batch.map_err(|e| {
            let refused = ragged_at_file_line(path, input, csv, csv_read_error(path, e));
            trip.promote(quotes.promote(path, input, 0, refused))
        })?;
        let take = batch.num_rows().min(remaining);
        for (col_idx, ui) in ui_types.iter_mut().enumerate() {
            let col = batch
                .column(col_idx)
                .as_any()
                .downcast_ref::<arrow::array::StringArray>()
                .expect("column read with Utf8 schema");
            if text_column[col_idx] {
                let live = promotable[col_idx] || integral[col_idx] || stamped[col_idx];
                for cell in (0..take)
                    .filter(|&row| !col.is_null(row))
                    .map(|row| col.value(row))
                    .filter(|cell| !cell.is_empty())
                {
                    let bare = !is_padded(cell) || !padding.holds(col_idx);
                    marker_scans[col_idx].observe(cell, bare);
                    if live {
                        seen[col_idx] = true;
                        promotable[col_idx] &= bare && strict_float(cell).is_some();
                        integral[col_idx] &= bare && strict_int(cell).is_some();
                        stamped[col_idx] = stamped[col_idx] && strict_timestamp(cell).is_some();
                    }
                }
                continue;
            }
            if matches!(
                ui,
                UiType::Integer
                    | UiType::Float
                    | UiType::Boolean
                    | UiType::Date
                    | UiType::Timestamp
            ) && (0..take)
                .any(|row| !col.is_null(row) && rejects_sampled_value(*ui, col.value(row)))
            {
                *ui = UiType::String;
            }
        }
        remaining -= take;
        if remaining == 0 {
            break;
        }
    }
    for (i, ui) in ui_types.iter_mut().enumerate() {
        if seen[i] && integral[i] {
            *ui = UiType::Integer;
        } else if seen[i] && promotable[i] {
            *ui = UiType::Float;
        } else if seen[i] && stamped[i] {
            *ui = UiType::Timestamp;
        }
    }
    let declared = declared_types(path, csv, inferred)?;
    let mut affected = marker_scans
        .iter()
        .zip(ui_types.iter())
        .zip(inferred.fields())
        .zip(declared)
        .filter(|(((_, ui), _), declared)| **ui == UiType::String && declared.is_none())
        .filter_map(|(((scan, _), field), _)| scan.note(field.name()).map(|note| (field, note)));
    let mut notes: Vec<Note> = affected
        .by_ref()
        .take(PER_COLUMN_NOTES)
        .map(|(_, note)| note)
        .collect();
    let rest: Vec<String> = affected.map(|(field, _)| field.name().clone()).collect();
    notes.extend(summary_note(&rest));
    Ok(notes)
}

fn summary_note(columns: &[String]) -> Option<Note> {
    if columns.is_empty() {
        return None;
    }
    let first = listed(columns.iter().map(|c| quoted(c)), ", ");
    let (noun, verb) = if columns.len() == 1 {
        ("column", "was")
    } else {
        ("columns", "were")
    };
    Some(Note::new(
        format!(
            "{} more {noun} {verb} read as text for the same reason (first: {first}); each holds a missing-value marker among values that would otherwise be one type. To get a typed column, empty those cells or remove the markers in the program that wrote the file.",
            columns.len()
        ),
        NoteDetail {
            columns: columns.to_vec(),
            count: Some(columns.len() as u64),
            ..NoteDetail::new(NoteKind::MissingMarkersAsText)
        },
    ))
}

const PER_COLUMN_NOTES: usize = 5;
