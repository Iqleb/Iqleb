use arrow::array::RecordBatch;
use arrow::csv::reader::Format;
use arrow::csv::ReaderBuilder;
use arrow::datatypes::SchemaRef;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use super::super::{open_text_counted, text_parallel, TextInput};
use super::dialect::{delimited, skip_directive};
use super::errors::{ragged_at_file_line, read_error};
use super::late::LateScan;
use super::padding::QuotedPadding;
use super::plain::{reads_plainly, Batches, PlainBatches};
use super::precision::{delivered, Tallies};
use super::quotes::{QuoteCheck, QuoteTrip};
use super::reader::{ByteBoundedReader, BATCH_BYTES};
use super::strict_text::{strict_text, text_strict};
use crate::format::{CsvOptions, InputFormat};
use crate::IqlebError;

pub(super) fn plain_workers(scanning: bool, csv: &CsvOptions, schema: &SchemaRef) -> Option<usize> {
    let allocation = crate::convert::resources::current().filter(|allocation| {
        allocation.parquet
            && !scanning
            && csv.has_default_record_boundaries()
            && reads_plainly(schema)
    })?;
    Some(if allocation.pipeline_depth == 0 {
        0
    } else {
        allocation.cpu.saturating_sub(1)
    })
}

pub(super) struct Sequential {
    pub(super) path: PathBuf,
    pub(super) format: InputFormat,
    pub(super) csv: CsvOptions,
    pub(super) schema: SchemaRef,
    pub(super) delimiter: u8,
    pub(super) directive_len: u64,
    pub(super) arrow_format: Format,
    pub(super) quotes: QuoteTrip,
    pub(super) padding: QuotedPadding,
    pub(super) precision: Tallies,
    pub(super) scan: Option<Arc<Mutex<LateScan>>>,
}

fn after(batch: RecordBatch, skipped: &mut usize) -> Option<RecordBatch> {
    let rows = batch.num_rows();
    let from = rows.min(*skipped);
    *skipped -= from;
    (from < rows).then(|| batch.slice(from, rows - from))
}

impl Sequential {
    fn input(&self) -> Result<(TextInput, Arc<AtomicU64>), IqlebError> {
        let (input, bytes_read) = open_text_counted(&self.path, delimited(&self.path, &self.csv))?;
        Ok((
            skip_directive(input, self.directive_len, &self.path)?,
            bytes_read,
        ))
    }

    pub(super) fn plain(
        self,
        workers: usize,
        stamp: text_parallel::FileStamp,
    ) -> Result<(Batches, Arc<AtomicU64>), IqlebError> {
        let (input, bytes_read) = self.input()?;
        let columns = (
            self.schema.clone(),
            self.padding.clone(),
            self.precision.clone(),
        );
        let (delimiter, header) = (self.delimiter, self.csv.has_header);
        let progress = bytes_read.clone();
        let batches = PlainBatches::new(
            input.reader,
            columns,
            delimiter,
            header,
            workers,
            move |rows| {
                text_parallel::ensure_unchanged(&self.path, &stamp)?;
                let (batches, read_again) = self.batches(rows)?;
                Ok(Box::new(batches.inspect(move |_| {
                    progress.fetch_max(read_again.load(Ordering::Relaxed), Ordering::Relaxed);
                })) as Batches)
            },
        );
        Ok((Box::new(batches), bytes_read))
    }

    pub(super) fn batches(
        self,
        rows_before: usize,
    ) -> Result<(Batches, Arc<AtomicU64>), IqlebError> {
        let (TextInput { reader, trip }, bytes_read) = self.input()?;
        let Self {
            path,
            format,
            csv,
            schema,
            delimiter,
            arrow_format,
            quotes,
            padding,
            precision,
            scan,
            ..
        } = self;
        let strict = text_strict(&schema);
        let has_header = csv.has_header;
        let reader = ByteBoundedReader::new(
            move |rows, first| {
                ReaderBuilder::new(strict.clone())
                    .with_format(arrow_format.clone().with_header(has_header && first))
                    .with_batch_size(rows)
                    .build_decoder()
            },
            &schema,
            QuoteCheck::new(reader, &csv, delimiter, &quotes),
            BATCH_BYTES,
        );
        let first_line = 1 + usize::from(csv.has_header);
        let (mut rows_seen, mut skipped) = (rows_before, rows_before);
        let batches = reader.filter_map(move |b| {
            let batch = b.map_err(|e| {
                let refused = read_error(&path, &schema, 0, e);
                let refused = ragged_at_file_line(&path, format, &csv, refused);
                trip.promote(quotes.promote(&path, format, 0, refused))
            });
            let batch = match batch {
                Ok(batch) => after(batch, &mut skipped)?,
                Err(error) => return Some(Err(error)),
            };
            let line = first_line + rows_seen;
            rows_seen += batch.num_rows();
            Some(match &scan {
                Some(scan) => {
                    scan.lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .check(&batch, &schema, line, &padding);
                    Ok(batch)
                }
                None => strict_text(batch, &schema, line, &padding)
                    .map(|batch| delivered(batch, &schema, &precision)),
            })
        });
        Ok((Box::new(batches), bytes_read))
    }
}
