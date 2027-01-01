use super::super::pages::page_headers_within;
use arrow::array::{Array, ArrayRef, Int64Array, ListArray, StringArray};
use arrow::buffer::OffsetBuffer;
use arrow::datatypes::{Field, Schema};
use arrow::record_batch::RecordBatch;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use parquet::arrow::ArrowWriter;
use parquet::basic::{Compression, Encoding};
use parquet::file::properties::{WriterProperties, WriterPropertiesBuilder};
use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;

fn rows(values: ArrayRef, each: usize, settings: WriterPropertiesBuilder, limit: u64) -> usize {
    let item = Arc::new(Field::new("item", values.data_type().clone(), true));
    let offsets = OffsetBuffer::from_lengths(vec![each; values.len() / each]);
    let list: ArrayRef = Arc::new(ListArray::new(item, offsets, values, None));
    let field = Field::new("l", list.data_type().clone(), true);
    let schema = Arc::new(Schema::new(vec![field]));
    let mut out = Vec::new();
    let mut writer =
        ArrowWriter::try_new(&mut out, schema.clone(), Some(settings.build())).unwrap();
    writer
        .write(&RecordBatch::try_new(schema, vec![list]).unwrap())
        .unwrap();
    writer.close().unwrap();
    let bytes = bytes::Bytes::from(out);
    let builder = ParquetRecordBatchReaderBuilder::try_new(bytes.clone()).unwrap();
    let mut file = Cursor::new(bytes);
    page_headers_within(Path::new("t.parquet"), &mut file, builder.metadata(), limit)
        .unwrap()
        .2
        .expect("a counted list")
}

fn plain() -> WriterPropertiesBuilder {
    WriterProperties::builder().set_dictionary_enabled(false)
}

#[test]
fn the_size_of_a_page_does_not_change_the_batch() {
    let values: ArrayRef = Arc::new(Int64Array::from_iter_values(0..600_000));
    let paged = |count| {
        let settings = plain()
            .set_compression(Compression::SNAPPY)
            .set_data_page_size_limit(usize::MAX)
            .set_data_page_row_count_limit(count);
        rows(values.clone(), 1, settings, 50_000)
    };
    let (small, large) = (paged(1000), paged(usize::MAX));
    assert!(small > 1);
    assert_eq!(large, small);
}

fn words(count: usize, repeats: usize) -> ArrayRef {
    Arc::new(StringArray::from_iter_values((0..count).map(|at| {
        let word = format!("{:03}", at % 1000);
        if at == 7 {
            word.repeat(repeats)
        } else {
            word
        }
    })))
}

#[test]
fn the_widest_value_of_a_page_sets_the_batch() {
    let delta = || plain().set_encoding(Encoding::DELTA_LENGTH_BYTE_ARRAY);
    assert_eq!(rows(words(4096, 4000), 1, delta(), 11_000), 1);
    assert!(rows(words(4096, 1), 1, delta(), 11_000) > 1);
}

#[test]
fn the_widest_entry_of_a_dictionary_sets_the_batch() {
    let batch = |repeats| {
        rows(
            words(65_536, repeats),
            8,
            WriterProperties::builder(),
            200_000,
        )
    };
    assert!(2 * batch(400) <= batch(1));
}
