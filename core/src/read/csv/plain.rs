use arrow::array::RecordBatch;
use arrow::datatypes::SchemaRef;
use std::cell::Cell;
use std::io::Read;

use super::super::text_parallel::{self, DecodeAhead};
use super::cutter::{Chunk, Cut, Cutter};
use super::padding::QuotedPadding;
use super::plain_batch::plain_batch;
use super::precision::{delivered, Tallies};
use super::reader::BATCH_BYTES;
use super::separators::Ends;
use crate::IqlebError;

pub(super) type Batches = Box<dyn Iterator<Item = Result<RecordBatch, IqlebError>> + Send>;
type Decoded = (Vec<u8>, Option<RecordBatch>);

const MAX_PLAIN_COLUMNS: usize = 1024;
const MOST_KEPT_ENDS: usize = 256 * 1024;
const AHEAD_BYTES: usize = 4 * BATCH_BYTES;

pub(super) fn reads_plainly(schema: &SchemaRef) -> bool {
    schema.fields().len() <= MAX_PLAIN_COLUMNS
}

pub(super) struct PlainBatches<R, F> {
    cutter: Option<Cutter<R>>,
    ahead: Option<DecodeAhead<Chunk, Decoded>>,
    schema: SchemaRef,
    precision: Tallies,
    rows: usize,
    ahead_bytes: usize,
    refused: bool,
    from_row: Option<F>,
    rest: Option<Batches>,
}

impl<R: Read, F: FnOnce(usize) -> Result<Batches, IqlebError>> PlainBatches<R, F> {
    pub(super) fn new(
        input: R,
        (schema, padding, precision): (SchemaRef, QuotedPadding, Tallies),
        delimiter: u8,
        header: bool,
        workers: usize,
        from_row: F,
    ) -> Self {
        let rows = (
            text_parallel::decode_batch_rows(&schema),
            text_parallel::sequential_batch_rows(&schema),
        );
        let header = header.then_some(schema.fields().len());
        let decoded_schema = schema.clone();
        Self {
            cutter: Some(Cutter::new(input, delimiter, rows, header, BATCH_BYTES)),
            ahead: Some(DecodeAhead::new(workers, move |(records, rows): Chunk| {
                thread_local! {
                    static ENDS: Cell<Ends> = Cell::default();
                }
                let mut ends = ENDS.take();
                let batch = plain_batch(&records, delimiter, &decoded_schema, &padding, &mut ends);
                if ends.found().len() <= MOST_KEPT_ENDS {
                    ENDS.set(ends);
                }
                let batch = batch.filter(|batch: &RecordBatch| rows.contains(&batch.num_rows()));
                (records, batch)
            })),
            schema,
            precision,
            rows: 0,
            ahead_bytes: 0,
            refused: false,
            from_row: Some(from_row),
            rest: None,
        }
    }

    fn restart(&mut self) -> Option<Result<RecordBatch, IqlebError>> {
        self.cutter = None;
        self.ahead = None;
        match (self.from_row.take()?)(self.rows) {
            Ok(rest) => self.rest.insert(rest).next(),
            Err(error) => {
                self.rest = Some(Box::new(std::iter::empty()));
                Some(Err(error))
            }
        }
    }
}

impl<R: Read, F: FnOnce(usize) -> Result<Batches, IqlebError>> Iterator for PlainBatches<R, F> {
    type Item = Result<RecordBatch, IqlebError>;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some(rest) = &mut self.rest {
            return rest.next();
        }
        loop {
            let ahead = self.ahead.as_mut()?;
            while ahead.has_room() && self.ahead_bytes + BATCH_BYTES <= AHEAD_BYTES {
                let Some(cutter) = &mut self.cutter else {
                    break;
                };
                match cutter.next() {
                    Some(Cut::Records(chunk)) => {
                        self.ahead_bytes += chunk.0.len();
                        ahead.send(chunk);
                    }
                    cut => {
                        self.refused = cut.is_some();
                        self.cutter = None;
                    }
                }
            }
            match ahead.wait() {
                None if self.refused => return self.restart(),
                None => return None,
                Some(Err(_) | Ok((_, None))) => return self.restart(),
                Some(Ok((records, Some(batch)))) => {
                    self.ahead_bytes -= records.len();
                    if let Some(cutter) = &mut self.cutter {
                        cutter.recycle(records);
                    }
                    if batch.num_rows() > 0 {
                        self.rows += batch.num_rows();
                        return Some(Ok(delivered(batch, &self.schema, &self.precision)));
                    }
                }
            }
        }
    }
}
