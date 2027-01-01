use arrow::array::RecordBatch;
use arrow::datatypes::SchemaRef;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use super::super::BatchSource;
use crate::format::{CsvOptions, InputFormat};
use crate::IqlebError;

use super::errors::first_rejected;
use super::open::open_delimited;
use super::padding::QuotedPadding;
use super::strict_text::{padded_columns, text_columns};

pub(crate) fn later_failures(
    (path, format): (&Path, InputFormat),
    csv: &CsvOptions,
    force_string: &[String],
    drain: impl FnOnce(BatchSource) -> Result<(), IqlebError>,
) -> Option<Vec<IqlebError>> {
    let scan = Arc::new(Mutex::new(LateScan::default()));
    drain(open_delimited(path, format, csv, force_string, Some(&scan)).ok()?).ok()?;
    let found = std::mem::take(&mut scan.lock().unwrap_or_else(PoisonError::into_inner).found);
    Some(found)
}

#[derive(Default)]
pub(super) struct LateScan {
    skip: Vec<bool>,
    found: Vec<IqlebError>,
}

impl LateScan {
    pub(super) fn check(
        &mut self,
        batch: &RecordBatch,
        schema: &SchemaRef,
        first_line: usize,
        padding: &QuotedPadding,
    ) {
        self.skip.resize(schema.fields().len(), false);
        let mut texts = text_columns(batch, schema);
        for (text, skipped) in texts.iter_mut().zip(&self.skip) {
            if *skipped {
                *text = None;
            }
        }
        let quoted = padded_columns(&texts, schema, padding);
        let mut from = 0;
        while let Some((row, hits, error)) =
            first_rejected(&texts, &quoted, schema, first_line, from)
        {
            for at in hits {
                texts[at] = None;
                self.skip[at] = true;
            }
            self.found.push(error);
            from = row + 1;
        }
    }
}
