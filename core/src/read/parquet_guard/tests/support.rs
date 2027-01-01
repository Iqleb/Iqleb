use super::super::levels::ColumnShape;
use super::super::page_header::PageHeaderLite;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use parquet::basic::{PageType, Type as PhysicalType};
use parquet::file::metadata::ParquetMetaData;
use std::io::{Read, Result, Seek, SeekFrom};

pub(super) const PLAIN: i32 = 0;

pub(super) fn sized_header(uncompressed_page_size: i32) -> PageHeaderLite {
    PageHeaderLite {
        type_: 1,
        uncompressed_page_size,
        compressed_page_size: 64,
        num_values: Some(10),
        v2_levels_byte_length: None,
        level_encodings: [None; 2],
        encoding: None,
        v2_level_lengths: None,
        uncompressed_flag_at: None,
        crc: None,
    }
}

pub(super) fn page(type_: PageType, num_values: i32, encoding: i32, size: i32) -> PageHeaderLite {
    PageHeaderLite {
        type_: type_ as i32,
        compressed_page_size: size,
        num_values: Some(num_values),
        encoding: Some(encoding),
        ..sized_header(size)
    }
}

pub(super) fn shape(
    physical_type: PhysicalType,
    max_definition: i16,
    max_repetition: i16,
) -> ColumnShape {
    ColumnShape {
        max_definition,
        max_repetition,
        physical_type,
        type_length: 4,
        padded_values: false,
        dictionary_entries: None,
    }
}

pub(super) fn metadata_of(bytes: &[u8]) -> ParquetMetaData {
    ParquetRecordBatchReaderBuilder::try_new(bytes::Bytes::copy_from_slice(bytes))
        .unwrap()
        .metadata()
        .as_ref()
        .clone()
}

pub(super) fn uleb(mut value: u64, out: &mut Vec<u8>) {
    while value >= 0x80 {
        out.push((value & 0x7f) as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

pub(super) fn zigzag(value: i64, out: &mut Vec<u8>) {
    uleb(((value << 1) ^ (value >> 63)) as u64, out);
}

pub(super) fn schema_element(name: &str, children: i32) -> Vec<u8> {
    let mut out = vec![0x48, name.len() as u8];
    out.extend_from_slice(name.as_bytes());
    if children != 0 {
        out.push(0x15);
        zigzag(children.into(), &mut out);
    }
    out.push(0);
    out
}

pub(super) struct CountingReader<R> {
    pub(super) inner: R,
    pub(super) bytes: u64,
}

impl<R: Read> Read for CountingReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        let read = self.inner.read(buf)?;
        self.bytes += read as u64;
        Ok(read)
    }
}

impl<R: Seek> Seek for CountingReader<R> {
    fn seek(&mut self, to: SeekFrom) -> Result<u64> {
        self.inner.seek(to)
    }
}
