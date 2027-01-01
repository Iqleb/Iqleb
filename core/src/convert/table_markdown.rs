use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use super::guarded::convert_recovering;
use super::run::Written;
use super::{output_len, ConvertOptions, ConvertReport, OnExisting, TempOutput};
use crate::cancel::{self, ConversionCancellation};
use crate::document_security::PrivateStaging;
use crate::format::{CsvOptions, DelimitedOutputOptions, InputFormat, OutputFormat};
use crate::note::split_notes;
use crate::progress::Progress;
use crate::{write, IqlebError};

struct Staged {
    _directory: PrivateStaging,
    values: PathBuf,
    written: Written,
}

#[allow(clippy::too_many_arguments)]
fn stage(
    input: &Path,
    output: &Path,
    format: InputFormat,
    options: &ConvertOptions,
    input_bytes: u64,
    cancellation: &ConversionCancellation,
    progress: &mut dyn FnMut(Progress),
) -> Result<Staged, IqlebError> {
    if options.verify_values {
        return Err(IqlebError::write_output_refused(
            output,
            "verification is not available for Markdown output of a table",
        ));
    }
    let export = ConvertOptions {
        to: OutputFormat::Csv,
        delimited: DelimitedOutputOptions::default(),
        fail_on_loss: false,
        csv: CsvOptions {
            all_strings: true,
            ..options.csv.clone()
        },
        ..options.clone()
    };
    let directory = PrivateStaging::new().map_err(|e| IqlebError::write_foreign(output, e))?;
    let values = directory.path().join("values.csv");
    let written = convert_recovering(
        input,
        &values,
        &export,
        OnExisting::Replace,
        format,
        input_bytes,
        cancellation,
        progress,
    )?;
    if options.fail_on_loss {
        crate::note::refuse_loss(&written.notes, output)?;
    }
    Ok(Staged {
        _directory: directory,
        values,
        written,
    })
}

fn render(
    staged: &Staged,
    out: &mut dyn Write,
    output: &Path,
    cancellation: &ConversionCancellation,
) -> Result<(), IqlebError> {
    let values = File::open(&staged.values).map_err(|e| IqlebError::write_foreign(output, e))?;
    write::markdown_table::write(values, out, &mut || {
        if cancellation.is_cancelled() {
            return Err(io::Error::other("cancelled"));
        }
        Ok(())
    })
    .and_then(|()| out.flush())
    .map_err(|e| {
        cancellation
            .checkpoint(output, cancel::ENCODE)
            .err()
            .unwrap_or_else(|| IqlebError::write_foreign(output, e))
    })
}

fn report(written: Written, input_bytes: u64, output_bytes: u64) -> ConvertReport {
    let (notes, note_details) = split_notes(written.notes);
    ConvertReport {
        sheets: written.sheets,
        rows: written.rows,
        input_bytes,
        output_bytes,
        notes,
        note_details,
        document: None,
        verification: None,
        image: None,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn convert_table_to_markdown(
    input: &Path,
    output: &Path,
    format: InputFormat,
    options: &ConvertOptions,
    on_existing: OnExisting,
    input_bytes: u64,
    cancellation: &ConversionCancellation,
    progress: &mut dyn FnMut(Progress),
) -> Result<ConvertReport, IqlebError> {
    let staged = stage(
        input,
        output,
        format,
        options,
        input_bytes,
        cancellation,
        progress,
    )?;
    let temp = TempOutput::reserve(output).map_err(|e| IqlebError::write_error(output, e))?;
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(temp.path())
        .map_err(|e| IqlebError::write_foreign(output, e))?;
    render(&staged, &mut BufWriter::new(file), output, cancellation)?;
    cancellation.checkpoint(output, cancel::COMMIT)?;
    temp.commit_with(output, on_existing)?;
    Ok(report(staged.written, input_bytes, output_len(output)?))
}

pub(super) fn stream_table(
    input: &Path,
    writer: &mut dyn Write,
    format: InputFormat,
    options: &ConvertOptions,
    cancellation: &ConversionCancellation,
    progress: &mut dyn FnMut(Progress),
) -> Result<ConvertReport, IqlebError> {
    let display = Path::new("standard output");
    let input_bytes = std::fs::metadata(input)
        .map_err(|e| IqlebError::io(input, e))?
        .len();
    let staged = stage(
        input,
        display,
        format,
        options,
        input_bytes,
        cancellation,
        progress,
    )?;
    render(&staged, &mut BufWriter::new(writer), display, cancellation)?;
    Ok(report(staged.written, input_bytes, 0))
}
