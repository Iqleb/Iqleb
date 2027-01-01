use arrow::array::RecordBatch;
use arrow::csv::reader::Decoder;
use arrow::csv::ReaderBuilder;
use arrow::datatypes::{Schema, SchemaRef};
use std::io::{BufRead, BufReader, Cursor, Read};
use std::path::Path;

use crate::convert::admission::MIB;

use super::super::text_parallel;
use crate::format::{CsvOptions, InputFormat};
use crate::IqlebError;

use super::errors::read_error;
use super::padding::QuotedPadding;
use super::quotes::{QuoteCheck, QuoteTrip};
use super::strict_text::{strict_text, text_strict};

pub(super) fn decode_range(
    path: &Path,
    format: InputFormat,
    (schema, padding): (&SchemaRef, &QuotedPadding),
    delimiter: u8,
    (start, _, records_before): (u64, u64, usize),
    reader: text_parallel::RangeReader,
) -> Vec<Result<RecordBatch, IqlebError>> {
    let quotes = QuoteTrip::default();
    let bounded = QuoteCheck::new(reader, &CsvOptions::default(), delimiter, &quotes);
    let reader = match ReaderBuilder::new(text_strict(schema))
        .with_header(false)
        .with_delimiter(delimiter)
        .with_batch_size(text_parallel::decode_chunk_rows(schema))
        .build(Cursor::new(NEUTRAL_PREFIX).chain(bounded))
    {
        Ok(r) => r,
        Err(e) => return vec![Err(IqlebError::read(path, e))],
    };
    let mut rows_seen = 0;
    text_parallel::collect_chunk(
        path,
        reader.map(|b| {
            b.map_err(|e| {
                let refused = read_error(path, schema, records_before, e);
                quotes.promote(path, format, start, refused)
            })
            .and_then(|batch| {
                let line = records_before + 1 + rows_seen;
                rows_seen += batch.num_rows();
                strict_text(batch, schema, line, padding)
            })
        }),
    )
}

pub(super) const NEUTRAL_PREFIX: &[u8] = b"\n";
pub(super) const UTF8_BOM: &[u8] = b"\xEF\xBB\xBF";

pub(super) fn primed(mut decoder: Decoder) -> Decoder {
    let _ = decoder.decode(NEUTRAL_PREFIX);
    decoder
}

pub(in crate::read) const BATCH_BYTES: usize = 8 * MIB;

pub(super) struct ByteBoundedReader<R: Read> {
    reader: BufReader<R>,
    build: Box<dyn Fn(usize, bool) -> Decoder + Send>,
    decoder: Decoder,
    batch_rows: usize,
    grown_rows: usize,
    batch_bytes: usize,
}

impl<R: Read> ByteBoundedReader<R> {
    pub(super) fn new(
        build: impl Fn(usize, bool) -> Decoder + Send + 'static,
        schema: &Schema,
        reader: R,
        batch_bytes: usize,
    ) -> Self {
        let batch_rows = text_parallel::decode_batch_rows(schema);
        Self {
            reader: BufReader::new(reader),
            decoder: primed(build(batch_rows, true)),
            build: Box::new(build),
            batch_rows,
            grown_rows: text_parallel::sequential_batch_rows(schema),
            batch_bytes,
        }
    }

    fn read(&mut self) -> Result<Option<RecordBatch>, arrow::error::ArrowError> {
        let mut fed = 0usize;
        loop {
            let buf = self.reader.fill_buf()?;
            let capacity = self.decoder.capacity();
            let over = fed >= self.batch_bytes;
            let end = if over {
                memchr::memchr2(b'\n', b'\r', buf).map_or(buf.len(), |at| at + 1)
            } else {
                buf.len().min(self.batch_bytes - fed)
            };
            let decoded = self.decoder.decode(&buf[..end])?;
            self.reader.consume(decoded);
            fed += decoded;
            if decoded == 0
                || self.decoder.capacity() == 0
                || (over && self.decoder.capacity() < capacity)
            {
                break;
            }
        }
        let batch = self.decoder.flush()?;
        if self.grown_rows > self.batch_rows
            && batch
                .as_ref()
                .is_some_and(|b| b.num_rows() == self.batch_rows)
            && !self.reader.fill_buf()?.is_empty()
        {
            self.batch_rows = self.grown_rows;
            self.decoder = primed((self.build)(self.batch_rows, false));
        }
        Ok(batch)
    }
}

impl<R: Read> Iterator for ByteBoundedReader<R> {
    type Item = Result<RecordBatch, arrow::error::ArrowError>;

    fn next(&mut self) -> Option<Self::Item> {
        self.read().transpose()
    }
}
