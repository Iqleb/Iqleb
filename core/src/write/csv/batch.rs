use arrow::array::RecordBatch;
use arrow::csv::writer::Terminator;
use arrow::csv::WriterBuilder;
use arrow::error::ArrowError;
use std::io::Write;
use std::path::Path;

use super::directive::DirectiveGuard;
use super::marked::MarkedBatch;
use super::slices::format_slices;
use super::temporal::{check_temporal, is_checked_temporal};
use crate::convert::resources;
use crate::format::{Compression, LineEnding};
use crate::progress::{Progress, ProgressThrottle};
use crate::read::BatchSource;
use crate::sniff::CANDIDATES;
use crate::IqlebError;

#[cfg(test)]
thread_local! {
    pub(super) static SHARED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn write_to<W: Write + ?Sized, F: FnMut(Progress)>(
    source: BatchSource,
    out: &mut W,
    input: &Path,
    display: &Path,
    delimiter: u8,
    sniffed: bool,
    header: bool,
    line_ending: LineEnding,
    progress: &mut ProgressThrottle<F>,
) -> Result<(), IqlebError> {
    let source = crate::binary::prepare_text(source, input);
    let mut guard = DirectiveGuard::new(out, delimiter);
    let quoted: Vec<u8> = if sniffed {
        CANDIDATES.into_iter().filter(|&c| c != delimiter).collect()
    } else {
        Vec::new()
    };
    let builder = |header: bool| {
        WriterBuilder::new()
            .with_header(header)
            .with_delimiter(delimiter)
            .with_line_terminator(match line_ending {
                LineEnding::Lf => Terminator::Any(b'\n'),
                LineEnding::Crlf => Terminator::CRLF,
            })
    };

    let schema = source.schema.clone();
    let checks_temporal = schema
        .fields()
        .iter()
        .any(|f| is_checked_temporal(f.data_type()));
    let jobs = resources::current()
        .filter(|_| !Compression::from_path(display).is_compressed())
        .map_or(0, |allocation| allocation.format_jobs);
    let mut wrote_a_batch = false;
    for batch in source.batches {
        let batch = batch?;
        if checks_temporal {
            check_temporal(&batch, &schema, input)?;
        }
        write_shared(&mut guard, &batch, jobs, &quoted, |first| {
            builder(header && first && !wrote_a_batch)
        })
        .map_err(|e| write_failure(display, e))?;
        progress.add(batch.num_rows() as u64);
        wrote_a_batch = true;
    }
    if !wrote_a_batch && header {
        write_batch(
            &mut guard,
            &RecordBatch::new_empty(schema),
            builder(true),
            &quoted,
        )
        .map_err(|e| write_failure(display, e))?;
    }
    guard
        .finish()
        .map_err(|e| IqlebError::write_foreign(display, e))
}

fn write_failure(display: &Path, error: ArrowError) -> IqlebError {
    match error {
        ArrowError::CsvError(text) => IqlebError::write_foreign(display, text),
        ArrowError::IoError(_, source) => IqlebError::write_foreign(display, source),
        other => IqlebError::write_foreign(display, other),
    }
}

pub(super) fn write_shared<W: Write>(
    out: &mut W,
    batch: &RecordBatch,
    jobs: usize,
    quoted: &[u8],
    builder: impl Fn(bool) -> WriterBuilder + Sync,
) -> Result<(), ArrowError> {
    let texts = format_slices(batch, jobs, |slice, first| {
        let mut text = Vec::new();
        write_batch(&mut text, slice, builder(first), quoted).ok()?;
        Some(text)
    });
    let Some(texts) = texts else {
        return write_batch(out, batch, builder(true), quoted);
    };
    #[cfg(test)]
    SHARED.set(SHARED.get() + texts.len());
    for text in texts {
        out.write_all(&text)?;
    }
    Ok(())
}

fn write_batch<W: Write>(
    out: &mut W,
    batch: &RecordBatch,
    builder: WriterBuilder,
    quoted: &[u8],
) -> Result<(), ArrowError> {
    let Some(marked) = MarkedBatch::new(batch, quoted) else {
        return builder.build(out).write(batch);
    };
    let mut buffer = Vec::new();
    builder.build(&mut buffer).write(&marked.batch)?;
    out.write_all(&marked.restore(&buffer))?;
    Ok(())
}
