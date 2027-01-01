use std::io::{self, Write};
use std::path::Path;

use super::guarded::convert_guarded;
use super::scan::declared_fallbacks;
use super::stream::stream_once;
use super::{process_resources, ConvertOptions, ConvertReport, OnExisting, ResourceArbiter};
use crate::cancel::ConversionCancellation;
use crate::note::{split_notes, Note};
use crate::progress::Progress;
use crate::IqlebError;

pub fn convert(
    input: &Path,
    output: &Path,
    options: &ConvertOptions,
    progress: impl FnMut(Progress),
) -> Result<ConvertReport, IqlebError> {
    convert_with_resources(input, output, options, process_resources(), progress)
}

pub fn convert_with_resources(
    input: &Path,
    output: &Path,
    options: &ConvertOptions,
    resources: &ResourceArbiter,
    progress: impl FnMut(Progress),
) -> Result<ConvertReport, IqlebError> {
    convert_with(
        input,
        output,
        options,
        OnExisting::Replace,
        resources,
        &ConversionCancellation::new(),
        progress,
    )
}

pub fn convert_with(
    input: &Path,
    output: &Path,
    options: &ConvertOptions,
    on_existing: OnExisting,
    resources: &ResourceArbiter,
    cancellation: &ConversionCancellation,
    mut progress: impl FnMut(Progress),
) -> Result<ConvertReport, IqlebError> {
    convert_guarded(
        input,
        output,
        options,
        on_existing,
        resources,
        cancellation,
        &mut progress,
    )
}

pub fn convert_with_cancellation(
    input: &Path,
    output: &Path,
    options: &ConvertOptions,
    cancellation: &ConversionCancellation,
    progress: impl FnMut(Progress),
) -> Result<ConvertReport, IqlebError> {
    convert_on_existing(
        input,
        output,
        options,
        OnExisting::Replace,
        cancellation,
        progress,
    )
}

pub fn convert_on_existing(
    input: &Path,
    output: &Path,
    options: &ConvertOptions,
    on_existing: OnExisting,
    cancellation: &ConversionCancellation,
    progress: impl FnMut(Progress),
) -> Result<ConvertReport, IqlebError> {
    convert_with(
        input,
        output,
        options,
        on_existing,
        process_resources(),
        cancellation,
        progress,
    )
}

struct Counted<W> {
    inner: W,
    written: u64,
}

impl<W: Write> Write for Counted<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let written = self.inner.write(buf)?;
        self.written += written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

pub fn convert_to_writer(
    input: &Path,
    options: &ConvertOptions,
    writer: impl Write,
    progress: impl FnMut(Progress),
) -> Result<ConvertReport, IqlebError> {
    convert_to_writer_with_cancellation(
        input,
        options,
        writer,
        &ConversionCancellation::new(),
        progress,
    )
}

pub fn convert_to_writer_with_cancellation(
    input: &Path,
    options: &ConvertOptions,
    writer: impl Write,
    cancellation: &ConversionCancellation,
    mut progress: impl FnMut(Progress),
) -> Result<ConvertReport, IqlebError> {
    let (forced, fallback_notes) = declared_fallbacks(input, options, cancellation);
    let mut counted = Counted {
        inner: writer,
        written: 0,
    };
    let report = stream_once(
        input,
        options,
        &mut counted,
        cancellation,
        &mut progress,
        &forced,
        fallback_notes,
    )?;
    Ok(ConvertReport {
        output_bytes: counted.written,
        ..report
    })
}

pub(super) fn plain_report(
    input_bytes: u64,
    output_bytes: u64,
    notes: impl IntoIterator<Item = Note>,
) -> ConvertReport {
    let (notes, note_details) = split_notes(notes);
    ConvertReport {
        sheets: Vec::new(),
        rows: 0,
        input_bytes,
        output_bytes,
        notes,
        note_details,
        document: None,
        verification: None,
        image: None,
    }
}
