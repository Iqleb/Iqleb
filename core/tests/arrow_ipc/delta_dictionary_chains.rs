use crate::common::write_file;
use arrow::array::{
    ArrayRef, Decimal128Array, DictionaryArray, FixedSizeBinaryArray, Int32Array, RecordBatch,
    StringArray,
};
use arrow::datatypes::{DataType, Field, Int32Type, Schema};
use arrow::ipc::writer::{DictionaryHandling, FileWriter, IpcWriteOptions};
use arrow::ipc::CompressionType;
use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat};
use std::path::Path;
use std::sync::Arc;

#[derive(Clone, Copy)]
enum Values {
    Text,
    OneByte,
    Decimal,
}

struct Chain {
    values: Values,
    batches: usize,
    per_delta: usize,
    columns: usize,
    codec: Option<CompressionType>,
}

impl Chain {
    fn new(batches: usize, per_delta: usize) -> Self {
        Chain {
            values: Values::Text,
            batches,
            per_delta,
            columns: 1,
            codec: None,
        }
    }

    fn bytes(&self) -> Vec<u8> {
        let count = self.batches * self.per_delta;
        let all: ArrayRef = match self.values {
            Values::Text => Arc::new(StringArray::from_iter_values(
                (0..count).map(|i| format!("v{i}")),
            )),
            Values::OneByte => Arc::new(
                FixedSizeBinaryArray::try_from_iter((0..count).map(|i| [i as u8])).unwrap(),
            ),
            Values::Decimal => Arc::new(
                Decimal128Array::from_iter_values(0..count as i128)
                    .with_precision_and_scale(20, 0)
                    .unwrap(),
            ),
        };
        let kind =
            DataType::Dictionary(Box::new(DataType::Int32), Box::new(all.data_type().clone()));
        let schema = Arc::new(Schema::new(
            (0..self.columns)
                .map(|column| Field::new(format!("c{column}"), kind.clone(), false))
                .collect::<Vec<_>>(),
        ));
        let options = IpcWriteOptions::default()
            .with_dictionary_handling(DictionaryHandling::Delta)
            .try_with_compression(self.codec)
            .unwrap();
        let mut out = Vec::new();
        let mut writer = FileWriter::try_new_with_options(&mut out, &schema, options).unwrap();
        for batch in 0..self.batches {
            let entries = (batch + 1) * self.per_delta;
            let column = || {
                let keys = Int32Array::from(vec![(entries - 1) as i32]);
                let values: ArrayRef = all.slice(0, entries);
                Arc::new(DictionaryArray::<Int32Type>::try_new(keys, values).unwrap()) as ArrayRef
            };
            let record = RecordBatch::try_new(
                schema.clone(),
                (0..self.columns).map(|_| column()).collect(),
            )
            .unwrap();
            writer.write(&record).unwrap();
        }
        writer.finish().unwrap();
        drop(writer);
        out
    }
}

fn convert_csv(dir: &Path, name: &str, bytes: &[u8]) -> Result<String, IqlebError> {
    let input = write_file(dir, name, bytes);
    let output = dir.join(format!("{name}.csv"));
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    convert(&input, &output, &options, |_| {})?;
    Ok(std::fs::read_to_string(output).unwrap())
}

fn rows(chain: &Chain) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let csv = convert_csv(dir.path(), "chain.arrow", &chain.bytes()).unwrap();
    csv.lines().map(str::to_string).collect()
}

#[test]
fn a_short_delta_chain_converts_every_row_against_the_full_dictionary() {
    let expected: Vec<String> = std::iter::once("c0".to_string())
        .chain((1..=40).map(|batch| format!("v{}", batch * 25 - 1)))
        .collect();
    assert_eq!(rows(&Chain::new(40, 25)), expected);
}

#[test]
fn short_delta_chains_of_other_value_types_convert_every_row() {
    for values in [Values::OneByte, Values::Decimal] {
        let chain = Chain {
            values,
            ..Chain::new(30, 10)
        };
        assert_eq!(rows(&chain).len(), 31);
    }
}

#[test]
fn short_delta_chains_of_several_columns_convert_every_row() {
    let chain = Chain {
        columns: 3,
        ..Chain::new(30, 10)
    };
    assert_eq!(rows(&chain).len(), 31);
}

#[test]
fn a_short_compressed_delta_chain_converts_every_row() {
    let chain = Chain {
        codec: Some(CompressionType::LZ4_FRAME),
        ..Chain::new(30, 10)
    };
    assert_eq!(rows(&chain).len(), 31);
}
