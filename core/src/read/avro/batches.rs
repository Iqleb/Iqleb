use super::errors::read_error;
use super::estimate::estimate_record_bytes;
use super::normalize::NormalizedRecord;
use super::plan::FieldPlan;
use super::temporal::take_refusal;
use super::AvroReader;
use super::BATCH_SIZE;
use super::MAX_AVRO_ALLOCATION_BYTES;
use crate::{Detail, IqlebError};
use apache_avro::types::Value;
use arrow::datatypes::SchemaRef;
use arrow::error::ArrowError;
use std::path::PathBuf;
use std::sync::Arc;

pub(super) struct AvroBatches {
    pub(super) reader: AvroReader,
    pub(super) fields: Arc<Vec<FieldPlan>>,
    pub(super) schema: SchemaRef,
    pub(super) path: PathBuf,
    pub(super) pending: Option<Value>,
    pub(super) done: bool,
    pub(super) decoded_value_bytes: u64,
    pub(super) decoded_value_limit: u64,
}

impl Iterator for AvroBatches {
    type Item = Result<arrow::array::RecordBatch, IqlebError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }

        let mut rows = Vec::with_capacity(BATCH_SIZE);
        let mut bytes = 0usize;
        while rows.len() < BATCH_SIZE {
            let value = if let Some(value) = self.pending.take() {
                value
            } else {
                match self.reader.next() {
                    Some(Ok(value)) => value,
                    Some(Err(error)) => {
                        self.done = true;
                        return Some(Err(read_error(&self.path, error)));
                    }
                    None => {
                        self.done = true;
                        break;
                    }
                }
            };

            let value_bytes = estimate_record_bytes(&value, &self.fields, 0);
            if value_bytes > MAX_AVRO_ALLOCATION_BYTES {
                self.done = true;
                return Some(Err(IqlebError::NeedsMemory {
                    path: self.path.display().to_string(),
                    detail: Detail::avro_refused(format!(
                        "one Avro record expands past the {}-byte batch safety limit",
                        MAX_AVRO_ALLOCATION_BYTES
                    )),
                }));
            }
            if !rows.is_empty() && bytes.saturating_add(value_bytes) > MAX_AVRO_ALLOCATION_BYTES {
                self.pending = Some(value);
                break;
            }
            let decoded = self.decoded_value_bytes.saturating_add(value_bytes as u64);
            if decoded > self.decoded_value_limit {
                self.done = true;
                return Some(Err(IqlebError::NeedsMemory {
                    path: self.path.display().to_string(),
                    detail: Detail::avro_refused(format!(
                        "decoded Avro values exceed the {}-byte expansion limit for this input",
                        self.decoded_value_limit
                    )),
                }));
            }
            self.decoded_value_bytes = decoded;
            bytes = bytes.saturating_add(value_bytes);
            rows.push(value);
        }

        if rows.is_empty() {
            return None;
        }

        let normalized: Vec<_> = rows
            .iter()
            .map(|row| NormalizedRecord {
                value: row,
                fields: &self.fields,
            })
            .collect();
        let mut decoder = match arrow::json::ReaderBuilder::new(self.schema.clone())
            .with_batch_size(rows.len())
            .build_decoder()
        {
            Ok(decoder) => decoder,
            Err(error) => return Some(Err(IqlebError::read(&self.path, error))),
        };
        if let Err(error) = decoder.serialize(&normalized) {
            return Some(Err(take_refusal(&self.path).unwrap_or_else(|| {
                IqlebError::read_ours(&self.path, decoder_text(error), Detail::avro_refused)
            })));
        }
        match decoder.flush() {
            Ok(Some(batch)) => Some(Ok(batch)),
            Ok(None) => Some(Err(IqlebError::read_detail(
                &self.path,
                Detail::avro_refused("Avro rows produced no Arrow batch"),
            ))),
            Err(error) => Some(Err(IqlebError::read(&self.path, decoder_text(error)))),
        }
    }
}

fn decoder_text(error: ArrowError) -> String {
    match error {
        ArrowError::JsonError(message) => message,
        other => other.to_string(),
    }
}
