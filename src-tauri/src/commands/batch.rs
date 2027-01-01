use std::path::Path;

use serde::Serialize;

use iqleb_core::{
    split_notes, ConversionCancellation, ConvertOptions, CsvOptions, DocumentConversionReport,
    IqlebError, Note, NoteDetail, NoteKind, SheetSelector,
};

use crate::commands::convert::ActiveConversions;
use crate::error::{internal_error, AppError, AppErrorKind};
use crate::inputs::html_tables::Reading;
use crate::inputs::saving::Destination;
use crate::inputs::Reservation;
use crate::known_outputs::KnownOutputs;
use crate::publish::{CheckLevel, PUBLISHED_FIELD};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "camelCase"))]
pub(crate) struct BatchFileOutcome {
    index: usize,
    input: String,
    pub(crate) ok: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts-export", ts(as = "Option<bool>", optional))]
    skipped: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts-export", ts(as = "Option<bool>", optional))]
    replaced: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) output_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    document: Option<DocumentConversionReport>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    notes: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    note_details: Vec<NoteDetail>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) input_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) output_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) verification: Option<CheckLevel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    duration_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) error: Option<AppError>,
}

impl BatchFileOutcome {
    pub(crate) fn failed(
        index: usize,
        input: String,
        advisory: Vec<Note>,
        error: AppError,
    ) -> Self {
        let (notes, note_details) = split_notes(advisory);
        BatchFileOutcome {
            index,
            input,
            ok: false,
            skipped: false,
            replaced: false,
            output_path: None,
            document: None,
            notes,
            note_details,
            input_bytes: None,
            output_bytes: None,
            verification: None,
            duration_ms: None,
            error: Some(error),
        }
    }

    pub(crate) fn skip_blank_sheet(self) -> Self {
        let blank = self.error.as_ref().is_some_and(|error| {
            error.kind == "empty-input"
                && error.fields.get("detailTag").map(String::as_str) == Some("sheet-is-empty")
        });
        BatchFileOutcome {
            skipped: blank,
            ..self
        }
    }

    pub(crate) fn naming_input(self, reading: &Reading) -> Self {
        BatchFileOutcome {
            error: self.error.map(|error| reading.naming_input(error)),
            ..self
        }
    }

    pub(crate) fn converted(&self) -> bool {
        self.ok
    }

    pub(crate) fn is_failure(&self) -> bool {
        !self.ok && !self.skipped
    }

    fn rolled_back(self, error: &AppError, replaced: bool) -> Self {
        match self.output_path.as_deref() {
            Some(path) if self.ok && !replaced && std::fs::remove_file(path).is_ok() => {
                Self::failed(self.index, self.input, Vec::new(), error.clone())
            }
            _ => self,
        }
    }

    fn cancelled(index: usize, label: String, input: &Path) -> Self {
        Self::failed(index, label, Vec::new(), run_cancelled(input))
    }
}

fn run_cancelled(input: &Path) -> AppError {
    AppError::from(IqlebError::Cancelled {
        path: input.display().to_string(),
        stage: "queue",
    })
}

pub(crate) fn convert_fanout(
    input: &Path,
    planned: &[(usize, String, Reservation)],
    jobs: usize,
    template: &ConvertOptions,
    sink: &BatchSink,
    keep_partial: bool,
    rolled_back: &AppError,
) -> Vec<BatchFileOutcome> {
    let outcomes = iqleb_core::map_conversions(planned, jobs, |(index, label, output)| {
        let options = ConvertOptions {
            sheet: Some(SheetSelector::Index(*index)),
            ..template.clone()
        };
        sink.convert(*index, label.clone(), input, output, &options)
    });
    if keep_partial || !outcomes.iter().any(BatchFileOutcome::is_failure) {
        return outcomes;
    }
    let cancelled = sink
        .cancellation
        .is_cancelled()
        .then(|| run_cancelled(input));
    let reason = cancelled.as_ref().unwrap_or(rolled_back);
    outcomes
        .into_iter()
        .zip(planned)
        .map(|(outcome, (_, _, output))| {
            let replaced = output.as_ref().is_ok_and(|output| output.replaces());
            outcome.rolled_back(reason, replaced)
        })
        .collect()
}

pub(crate) async fn run_registered<R: Send + 'static>(
    active: &ActiveConversions,
    operation_id: &str,
    work: impl FnOnce(ConversionCancellation) -> Result<R, AppError> + Send + 'static,
) -> Result<R, AppError> {
    let cancellation = ConversionCancellation::new();
    active.register(operation_id, cancellation.clone())?;
    let joined = tauri::async_runtime::spawn_blocking(move || work(cancellation)).await;
    active.finish(operation_id);
    joined.map_err(internal_error)?
}

pub(crate) struct BatchSink<'a> {
    pub(crate) known: &'a KnownOutputs,
    pub(crate) cancellation: &'a ConversionCancellation,
    pub(crate) emit: &'a (dyn Fn(&BatchFileOutcome) + Sync),
}

impl BatchSink<'_> {
    pub(crate) fn convert(
        &self,
        index: usize,
        label: String,
        input: &Path,
        output: &Reservation,
        options: &ConvertOptions,
    ) -> BatchFileOutcome {
        let outcome = self.convert_or_skip(index, label, input, output, options);
        (self.emit)(&outcome);
        outcome
    }

    fn convert_or_skip(
        &self,
        index: usize,
        label: String,
        input: &Path,
        output: &Reservation,
        options: &ConvertOptions,
    ) -> BatchFileOutcome {
        if self.cancellation.is_cancelled() {
            return BatchFileOutcome::cancelled(index, label, input);
        }
        let output = match output {
            Ok(output) => output,
            Err(error) => {
                return BatchFileOutcome {
                    skipped: error.kind == AppErrorKind::InsideOutputFolder.as_str(),
                    ..BatchFileOutcome::failed(index, label, Vec::new(), error.clone())
                }
            }
        };
        let outcome = batch_outcome(index, label, input, output, options);
        if outcome.ok {
            self.known.record(output.path().to_path_buf());
        } else if let Some(error) = &outcome.error {
            crate::publish::record_kept(self.known, error);
        }
        let published = |error: &AppError| error.fields.contains_key(PUBLISHED_FIELD);
        BatchFileOutcome {
            replaced: output.replaces() && outcome.error.as_ref().is_none_or(published),
            ..outcome
        }
    }
}

pub(crate) fn batch_outcome<'a>(
    index: usize,
    label: String,
    input: &Path,
    output: impl Into<Destination<'a>>,
    options: &ConvertOptions,
) -> BatchFileOutcome {
    let output = output.into();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if let Err(error) = crate::inputs::ensure_regular_input(input) {
            return (Vec::new(), Err(error.into()));
        }
        let advisory: Vec<Note> = encoding_advisory(input, &options.csv)
            .into_iter()
            .chain(text_advisory(input, &options.csv, options.to))
            .collect();
        let converted = crate::publish::convert_proved(
            input,
            output,
            options,
            &ConversionCancellation::new(),
            |_| {},
            || {},
        );
        (advisory, converted)
    }));

    match result {
        Ok((advisory, Ok(published))) => {
            let report = published.report;
            let (mut notes, mut note_details) = split_notes(advisory);
            notes.extend(report.notes);
            note_details.extend(report.note_details);
            BatchFileOutcome {
                index,
                input: label,
                ok: true,
                skipped: false,
                replaced: false,
                output_path: Some(output.path.display().to_string()),
                document: report.document,
                notes,
                note_details,
                input_bytes: Some(report.input_bytes),
                output_bytes: Some(report.output_bytes),
                verification: published.verification,
                duration_ms: Some(published.duration_ms),
                error: None,
            }
        }
        Ok((advisory, Err(error))) => BatchFileOutcome::failed(index, label, advisory, error),
        Err(_) => BatchFileOutcome::failed(
            index,
            label,
            Vec::new(),
            internal_error("the converter crashed on this file"),
        ),
    }
}

fn encoding_advisory(input: &Path, csv: &CsvOptions) -> Option<Note> {
    let format = iqleb_core::InputFormat::from_path(input).ok()?;
    let encoding = iqleb_core::detected_encoding(input, format, csv)?;
    Some(Note::new(
        format!(
            "This file was read as {encoding}, the code page its bytes show, because it is \
             not UTF-8. If its text looks wrong, pick its encoding under Text encoding in \
             Text options."
        ),
        NoteDetail {
            key: Some(encoding.to_string()),
            ..NoteDetail::new(NoteKind::DetectedEncoding)
        },
    ))
}

fn text_advisory(input: &Path, csv: &CsvOptions, to: iqleb_core::OutputFormat) -> Option<Note> {
    if crate::shell_common::is_prose_document(input, csv, to) {
        return None;
    }
    if iqleb_core::txt_looks_non_tabular(input, csv).unwrap_or(false) {
        return Some(Note::new(
            "This file doesn't look like tabular data — no delimiter (comma, tab, semicolon \
             or pipe) recurs in its first lines.",
            NoteDetail::new(NoteKind::NonTabular),
        ));
    }
    let delimiter = iqleb_core::suggested_delimiter(input, csv).ok().flatten()?;
    let own = crate::shell_strings::extension_delimiter(input);
    Some(Note::new(
        format!(
            "This file was read with '{delimiter}' as its delimiter, because '{delimiter}' \
             recurs in its first lines where '{own}', the default for its extension, does not. \
             To split it on '{own}' instead, set '{own}' as the delimiter in Text options."
        ),
        NoteDetail {
            key: Some(delimiter.to_string()),
            ..NoteDetail::new(NoteKind::SuggestedDelimiter)
        },
    ))
}

#[cfg(test)]
mod encoding_tests;
#[cfg(test)]
mod replaced_tests;
#[cfg(test)]
mod tests;
