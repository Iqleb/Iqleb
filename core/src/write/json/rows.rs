use arrow::array::RecordBatch;
use serde_json::Value;
use std::io::Write;
use std::ops::Range;
use std::path::Path;

use super::cell_to_json;
use super::cells::{Cells, Objects};
use crate::read::json::MAX_JSON_RECORD_BYTES;
use crate::IqlebError;

const MAX_SHARED_RECORD_BYTES: usize = 1 << 20;

pub(super) struct Layout {
    pub(super) before_first: &'static [u8],
    pub(super) before: &'static [u8],
    pub(super) after: &'static [u8],
}

#[derive(Clone, Copy)]
pub(super) struct Target<'a> {
    pub(super) input: &'a Path,
    pub(super) display: &'a Path,
    pub(super) layout: &'a Layout,
}

pub(super) struct Rows<'a> {
    batch: &'a RecordBatch,
    target: Target<'a>,
    written: u64,
    objects: Option<Objects<'a>>,
    largest: usize,
}

#[derive(Default)]
pub(super) struct Text {
    pub(super) bytes: Vec<u8>,
    pub(super) next: usize,
    pub(super) refusal: Option<IqlebError>,
}

impl<'a> Rows<'a> {
    pub(super) fn new(
        batch: &'a RecordBatch,
        rows: Range<usize>,
        target: Target<'a>,
        written: u64,
    ) -> Self {
        let objects = Objects::of_batch(batch, target.input);
        let largest = objects
            .as_ref()
            .map_or(usize::MAX, |objects| objects.largest(rows));
        Self {
            batch,
            target,
            written,
            objects,
            largest,
        }
    }

    pub(super) fn can_be_shared(&self) -> bool {
        self.largest <= MAX_SHARED_RECORD_BYTES
    }

    pub(super) fn format(&self, rows: Range<usize>, enough: usize, mut bytes: Vec<u8>) -> Text {
        bytes.clear();
        let mut next = rows.start;
        let mut refusal = None;
        while next < rows.end && bytes.len() < enough {
            let start = bytes.len();
            if let Err(error) = self.write_row(next, &mut bytes) {
                bytes.truncate(start);
                refusal = Some(error);
                break;
            }
            next += 1;
        }
        Text {
            bytes,
            next,
            refusal,
        }
    }

    pub(super) fn pieces<'t>(&self, start: usize, record: &'t [u8]) -> [&'t [u8]; 3] {
        let before = self.before(start).len();
        let after = record.len() - self.target.layout.after.len();
        [&record[..before], &record[before..after], &record[after..]]
    }

    fn before(&self, row: usize) -> &'static [u8] {
        if self.written + row as u64 == 0 {
            self.target.layout.before_first
        } else {
            self.target.layout.before
        }
    }

    fn write_row(&self, row: usize, bytes: &mut Vec<u8>) -> Result<(), IqlebError> {
        bytes.extend_from_slice(self.before(row));
        match &self.objects {
            Some(objects)
                if self.largest <= MAX_JSON_RECORD_BYTES
                    || objects.at_most(row) <= MAX_JSON_RECORD_BYTES =>
            {
                objects.write(row, bytes)?
            }
            _ => {
                let value = row_to_json(self.batch, row, self.target.input)?;
                write_record(
                    &value,
                    MAX_JSON_RECORD_BYTES,
                    self.written + row as u64 + 1,
                    self.target.display,
                    bytes,
                )?;
            }
        }
        bytes.extend_from_slice(self.target.layout.after);
        Ok(())
    }
}

fn row_to_json(batch: &RecordBatch, row: usize, input: &Path) -> Result<Value, IqlebError> {
    let mut object = serde_json::Map::new();
    for (col, field) in batch.schema_ref().fields().iter().enumerate() {
        object.insert(field.name().clone(), cell_to_json(batch, col, row, input)?);
    }
    Ok(Value::Object(object))
}

struct Limited<'a> {
    bytes: &'a mut Vec<u8>,
    size: usize,
    limit: usize,
}

impl Write for Limited<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.size += buf.len();
        if self.size <= self.limit {
            self.bytes.extend_from_slice(buf);
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

pub(super) fn write_record(
    value: &Value,
    limit: usize,
    row: u64,
    display: &Path,
    bytes: &mut Vec<u8>,
) -> Result<(), IqlebError> {
    let mut record = Limited {
        bytes,
        size: 0,
        limit,
    };
    serde_json::to_writer(&mut record, value).map_err(|e| IqlebError::write_foreign(display, e))?;
    if record.size > limit {
        return Err(IqlebError::JsonRecordLimit {
            row,
            size: record.size as u64,
        });
    }
    Ok(())
}
