use arrow::array::BooleanBufferBuilder;
use arrow::array::RecordBatch;
use arrow::buffer::NullBuffer;
use arrow::datatypes::{DataType, Field, Fields, Schema, SchemaRef};
use arrow::error::ArrowError;
use orc_rust::array_decoder::{array_decoder_factory, ArrayBatchDecoder, NaiveStripeDecoder};
use orc_rust::error::OrcError;
use orc_rust::projection::ProjectionMask;
use orc_rust::reader::metadata::FileMetadata;
use orc_rust::schema::RootDataType;
use orc_rust::statistics::TypeStatistics;
use orc_rust::stripe::{Stripe, StripeMetadata};
use orc_rust::ArrowReaderBuilder;
#[cfg(test)]
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
#[cfg(test)]
use std::sync::Mutex;

use super::admission::{admit, admit_lists, StripeLimits};
use super::chunks::GuardedFile;
use super::errors::{
    column_undecodable, is_damage, is_text_error, names_column, read_error, text_refusal,
};
use super::list_elements::{peak_elements, ListColumn};
use super::present_counts::check_present_streams;
use super::stream_layout::{check_stream_layout, Shape};
use super::stream_sets::check_data_streams;
use super::text_charge::charged_rows;
use super::writer_zone::{patch_writer_zone, INVALID_WRITER_ZONE};
use crate::read::guard::Charge;
use crate::read::BATCH_SIZE;
use crate::IqlebError;

const ROW_OVERHEAD_BYTES: u64 = 16;

#[cfg(test)]
pub(super) static STRIPE_STEPS: Mutex<BTreeMap<PathBuf, usize>> = Mutex::new(BTreeMap::new());

#[cfg_attr(not(test), allow(unused_variables))]
fn stripe_info<'a>(
    metadata: &'a FileMetadata,
    path: &Path,
    at: usize,
) -> Option<&'a StripeMetadata> {
    #[cfg(test)]
    if let Some(steps) = STRIPE_STEPS.lock().unwrap().get_mut(path) {
        *steps += 1;
    }
    metadata.stripe_metadatas().get(at)
}

pub(super) struct StripeBatches {
    pub(super) builder: ArrowReaderBuilder<GuardedFile>,
    pub(super) reader: GuardedFile,
    pub(super) schema: SchemaRef,
    pub(super) projected: RootDataType,
    pub(super) batch_rows: usize,
    pub(super) stripe_rows: usize,
    pub(super) text: Option<RootDataType>,
    pub(super) next_stripe: usize,
    pub(super) current: Option<NaiveStripeDecoder>,
    pub(super) path: PathBuf,
    pub(super) compression: u64,
    pub(super) timestamps: bool,
    pub(super) limits: StripeLimits,
    pub(super) charge: Option<Charge>,
    pub(super) lists: Vec<ListColumn>,
    pub(super) fixed_width: Vec<(u32, String)>,
    pub(super) shapes: HashMap<u32, Shape>,
    pub(super) list_charge: Option<Charge>,
}

impl StripeBatches {
    fn refusal(&mut self, error: impl Into<ArrowError>) -> IqlebError {
        let error = error.into();
        let stripe = self.next_stripe - 1;
        if is_text_error(&error) {
            if let Some((at, column)) = self.failing_column(stripe, is_text_error) {
                let column = self.struct_path(stripe, at, column, is_text_error);
                return text_refusal(&self.path, column, stripe);
            }
        } else if names_column(&self.path, &error) {
            if let Some((at, column)) = self.failing_column(stripe, is_damage) {
                let column = self.struct_path(stripe, at, column, is_damage);
                return column_undecodable(&self.path, column);
            }
        }
        read_error(&self.path, error)
    }

    fn failing_column(
        &mut self,
        stripe: usize,
        failed_with: fn(&(dyn std::error::Error + 'static)) -> bool,
    ) -> Option<(usize, String)> {
        let metadata = self.builder.file_metadata();
        let info = metadata.stripe_metadatas().get(stripe)?;
        let root = metadata.root_data_type();
        root.children().iter().enumerate().find_map(|(at, child)| {
            let mask = ProjectionMask::roots(root, [child.data_type().column_index()]);
            let projected = root.project(&mask);
            let schema = Arc::new(Schema::new(vec![self.schema.field(at).clone()]));
            let mut decoder = Stripe::new(&mut self.reader, metadata, &projected, info)
                .and_then(|stripe| NaiveStripeDecoder::new(stripe, schema, self.stripe_rows))
                .map_err(ArrowError::from);
            let failed = match decoder.as_mut() {
                Ok(decoder) => decoder.any(|batch| batch.as_ref().is_err_and(|e| failed_with(e))),
                Err(error) => failed_with(error),
            };
            failed.then(|| (at, child.name().to_owned()))
        })
    }

    fn struct_path(
        &mut self,
        stripe: usize,
        at: usize,
        mut name: String,
        failed_with: fn(&(dyn std::error::Error + 'static)) -> bool,
    ) -> String {
        let metadata = self.builder.file_metadata();
        let root = metadata.root_data_type();
        let mask = ProjectionMask::roots(root, [root.children()[at].data_type().column_index()]);
        let Some(Ok(stripe)) = metadata
            .stripe_metadatas()
            .get(stripe)
            .map(|info| Stripe::new(&mut self.reader, metadata, &root.project(&mask), info))
        else {
            return name;
        };
        let Some(mut column) = stripe.columns().first().cloned() else {
            return name;
        };
        let batch_rows = self.stripe_rows;
        let fails =
            |structs: &[_], field: Option<(&_, &Field)>| {
                structs
                    .iter()
                    .map(|parent| {
                        array_decoder_factory(parent, &DataType::Struct(Fields::empty()), &stripe)
                    })
                    .chain(field.map(|(child, field)| {
                        array_decoder_factory(child, field.data_type(), &stripe)
                    }))
                    .collect::<Result<Vec<_>, _>>()
                    .is_ok_and(|chain| {
                        decode_fails(
                            chain,
                            failed_with,
                            stripe.stream_map().root_present().map(PresentBits::new),
                            stripe.number_of_rows(),
                            batch_rows,
                        )
                    })
            };
        let mut field: &Field = self.schema.field(at);
        let mut structs = Vec::new();
        while let DataType::Struct(fields) = field.data_type() {
            structs.push(column.clone());
            let failed = column
                .children()
                .into_iter()
                .zip(fields)
                .find(|(child, field)| fails(&structs, Some((child, field))));
            let Some((child, child_field)) = failed else {
                return name;
            };
            name = format!("{name}.{}", child.name());
            column = child;
            field = child_field;
        }
        name
    }
}

struct PresentBits<R: Read> {
    bytes: std::io::Bytes<BufReader<R>>,
    run: usize,
    repeat: Option<u8>,
    byte: u8,
    bits: u32,
}

impl<R: Read> PresentBits<R> {
    fn new(stream: R) -> Self {
        Self {
            bytes: BufReader::new(stream).bytes(),
            run: 0,
            repeat: None,
            byte: 0,
            bits: 0,
        }
    }

    fn read(&mut self) -> Option<u8> {
        self.bytes.next()?.ok()
    }

    fn next_byte(&mut self) -> Option<u8> {
        if self.run == 0 {
            let control = self.read()? as i8;
            self.run = usize::from(control.unsigned_abs());
            self.repeat = None;
            if control >= 0 {
                self.run = usize::from(control as u8) + 3;
                self.repeat = Some(self.read()?);
            }
        }
        self.run -= 1;
        self.repeat.or_else(|| self.read())
    }

    fn next_bit(&mut self) -> Option<bool> {
        if self.bits == 0 {
            self.byte = self.next_byte()?;
            self.bits = 8;
        }
        self.bits -= 1;
        Some((self.byte >> self.bits) & 1 == 1)
    }

    fn batch(&mut self, size: usize) -> Option<NullBuffer> {
        let mut bits = BooleanBufferBuilder::new(0);
        for _ in 0..size {
            bits.append(self.next_bit()?);
        }
        Some(NullBuffer::new(bits.finish()))
    }
}

fn decode_fails(
    mut chain: Vec<Box<dyn ArrayBatchDecoder>>,
    failed_with: fn(&(dyn std::error::Error + 'static)) -> bool,
    mut root: Option<PresentBits<impl Read>>,
    rows: usize,
    batch_rows: usize,
) -> bool {
    (0..rows)
        .step_by(batch_rows)
        .find_map(|start| {
            let size = batch_rows.min(rows - start);
            let mut present = match root.as_mut().map(|root| root.batch(size)) {
                None => None,
                Some(None) => return Some(false),
                Some(bits) => bits,
            };
            chain
                .iter_mut()
                .find_map(|decoder| match decoder.next_batch(size, present.as_ref()) {
                    Ok(array) => {
                        present = array.nulls().cloned();
                        None
                    }
                    Err(error) => Some(failed_with(&error)),
                })
        })
        .unwrap_or(false)
}

impl Iterator for StripeBatches {
    type Item = Result<RecordBatch, IqlebError>;

    fn next(&mut self) -> Option<Self::Item> {
        self.step().transpose()
    }
}

impl StripeBatches {
    fn step(&mut self) -> Result<Option<RecordBatch>, IqlebError> {
        loop {
            if let Some(decoder) = self.current.as_mut() {
                match decoder.next() {
                    Some(batch) => return batch.map(Some).map_err(|e| self.refusal(e)),
                    None => {
                        self.current = None;
                        self.charge = None;
                        self.list_charge = None;
                    }
                }
            }
            let metadata = self.builder.file_metadata();
            let Some(info) = stripe_info(metadata, &self.path, self.next_stripe) else {
                return Ok(None);
            };
            self.next_stripe += 1;
            self.charge = admit(
                &mut self.reader,
                &self.path,
                info,
                self.compression,
                &self.limits,
            )?;
            check_data_streams(
                &self.reader,
                &self.path,
                info,
                self.compression,
                &self.fixed_width,
                &self.limits,
            )?;
            check_stream_layout(
                &self.reader,
                &self.path,
                info,
                self.compression,
                &self.shapes,
                &self.limits,
            )?;
            check_present_streams(
                &self.reader,
                &self.path,
                info,
                self.compression,
                metadata.root_data_type(),
                &self.limits,
            )?;
            if !self.lists.is_empty() {
                let elements = peak_elements(
                    &self.reader,
                    &self.path,
                    info,
                    self.compression,
                    &self.lists,
                    self.batch_rows as u64,
                    &self.limits,
                )?;
                if let Some(elements) = elements {
                    self.list_charge = Some(admit_lists(
                        &self.path,
                        &self.limits.budget,
                        elements,
                        self.limits.process_memory,
                    )?);
                }
            }
            let open = |reader: &mut GuardedFile, rows: usize| {
                Stripe::new(reader, metadata, &self.projected, info)
                    .and_then(|stripe| NaiveStripeDecoder::new(stripe, self.schema.clone(), rows))
            };
            let charge = |reader: &mut GuardedFile| match &self.text {
                Some(text) => charged_rows(
                    reader,
                    &self.path,
                    metadata,
                    text,
                    info,
                    self.batch_rows,
                    &self.limits,
                ),
                None => Ok(None),
            };
            let mut charged = charge(&mut self.reader)?;
            let mut decoder = open(&mut self.reader, charged.unwrap_or(self.batch_rows));
            if matches!(&decoder, Err(OrcError::OutOfSpec { msg, .. }) if msg.starts_with(INVALID_WRITER_ZONE))
            {
                patch_writer_zone(
                    &mut self.reader,
                    &self.path,
                    info,
                    self.compression,
                    self.timestamps,
                )?;
                charged = charge(&mut self.reader)?;
                decoder = open(&mut self.reader, charged.unwrap_or(self.batch_rows));
            }
            self.stripe_rows = charged.unwrap_or(self.batch_rows);
            match decoder {
                Ok(decoder) => self.current = Some(decoder),
                Err(error) => return Err(self.refusal(error)),
            }
        }
    }
}

fn text_bytes(stats: &[orc_rust::statistics::ColumnStatistics]) -> u64 {
    stats
        .iter()
        .filter_map(|column| match column.type_statistics() {
            Some(TypeStatistics::String { sum, .. } | TypeStatistics::Binary { sum }) => {
                Some(u64::try_from(*sum).unwrap_or(0))
            }
            _ => None,
        })
        .fold(0, u64::saturating_add)
}

pub(super) fn text_spans(metadata: &FileMetadata) -> Vec<(u64, u64)> {
    let stripes: Vec<(u64, u64)> = metadata
        .stripe_metadatas()
        .iter()
        .filter(|stripe| !stripe.column_statistics().is_empty())
        .map(|stripe| {
            (
                text_bytes(stripe.column_statistics()),
                stripe.number_of_rows(),
            )
        })
        .collect();
    if stripes.is_empty() {
        vec![(
            text_bytes(metadata.column_file_statistics()),
            metadata.number_of_rows(),
        )]
    } else {
        stripes
    }
}

pub(super) fn batch_rows(spans: &[(u64, u64)], limit: usize) -> usize {
    let per_row = spans
        .iter()
        .filter(|&&(_, rows)| rows > 0)
        .map(|&(bytes, rows)| bytes.div_ceil(rows).saturating_add(ROW_OVERHEAD_BYTES))
        .max();
    match per_row {
        None => BATCH_SIZE,
        Some(per_row) => usize::try_from((limit / 2) as u64 / per_row)
            .unwrap_or(BATCH_SIZE)
            .clamp(1, BATCH_SIZE),
    }
}
