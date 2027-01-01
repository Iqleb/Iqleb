use arrow::array::{ArrayRef, BinaryArray, RecordBatch};
use arrow::datatypes::{DataType, Field, Schema};
use parquet::arrow::ArrowWriter;
use parquet::basic::Compression;
use parquet::file::properties::WriterProperties;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct ParquetReaderSeed(pub u64);

impl ParquetReaderSeed {
    pub fn bytes(&mut self, count: usize) -> Vec<u8> {
        (0..count)
            .map(|_| {
                self.0 ^= self.0 << 13;
                self.0 ^= self.0 >> 7;
                self.0 ^= self.0 << 17;
                (self.0 >> 24) as u8
            })
            .collect()
    }
}

pub fn one_page_per_column(dir: &Path, columns: usize, page_bytes: usize) -> PathBuf {
    let fields: Vec<Field> = (0..columns)
        .map(|i| Field::new(format!("c{i}"), DataType::Binary, true))
        .collect();
    let schema = Arc::new(Schema::new(fields));
    let path = dir.join(format!("pages_{columns}_{page_bytes}.parquet"));
    let properties = WriterProperties::builder()
        .set_dictionary_enabled(false)
        .set_compression(Compression::UNCOMPRESSED)
        .set_data_page_size_limit(usize::MAX / 2)
        .set_data_page_row_count_limit(usize::MAX / 2)
        .build();
    let mut writer = ArrowWriter::try_new(
        std::fs::File::create(&path).unwrap(),
        schema.clone(),
        Some(properties),
    )
    .unwrap();
    let mut seeded = ParquetReaderSeed(7);
    let values: Vec<Vec<u8>> = (0..4).map(|_| seeded.bytes(page_bytes / 4)).collect();
    let column: ArrayRef = Arc::new(BinaryArray::from_iter_values(values.iter()));
    writer
        .write(&RecordBatch::try_new(schema, vec![column; columns]).unwrap())
        .unwrap();
    writer.close().unwrap();
    path
}
