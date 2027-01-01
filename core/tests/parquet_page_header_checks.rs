use crate::common;
use crate::common::error_fields::field;
use crate::common::options::options_for;
use crate::common::parquet_footer::{self, footer_range, parquet_bytes};

use arrow::array::{ArrayRef, Int32Array, Int64Array, ListArray, RecordBatch, StringArray};
use arrow::datatypes::Int32Type;
use iqleb_core::OutputFormat;
use parquet::basic::Compression;
use parquet::file::metadata::{ColumnChunkMetaData, ParquetMetaData, ParquetMetaDataReader};
use parquet::file::properties::{WriterProperties, WriterVersion};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

fn bytes(version: WriterVersion) -> Vec<u8> {
    in_row_groups(version, 1 << 20)
}

fn in_row_groups(version: WriterVersion, group_size: usize) -> Vec<u8> {
    let items = ListArray::from_iter_primitive::<Int32Type, _, _>(
        (0..40).map(|i| Some((0..i % 4).map(Some).collect::<Vec<_>>())),
    );
    let columns: Vec<(&str, ArrayRef)> = vec![
        ("id", Arc::new(Int64Array::from_iter_values(0..40))),
        (
            "name",
            Arc::new(StringArray::from_iter_values(
                (0..40).map(|i| format!("name{i}")),
            )),
        ),
        (
            "sparse",
            Arc::new(Int32Array::from_iter(
                (0..40).map(|i| (i % 3 == 0).then_some(i)),
            )),
        ),
        ("items", Arc::new(items)),
    ];
    let batch = RecordBatch::try_from_iter(columns).unwrap();
    let properties = WriterProperties::builder()
        .set_compression(Compression::UNCOMPRESSED)
        .set_writer_version(version)
        .set_dictionary_enabled(false)
        .set_max_row_group_row_count(Some(group_size))
        .build();
    parquet_bytes(&batch, Some(properties))
}

fn header_offsets(bytes: &[u8]) -> Vec<usize> {
    let metadata = ParquetMetaDataReader::decode_metadata(&bytes[footer_range(bytes)]).unwrap();
    metadata.row_groups()[0]
        .columns()
        .iter()
        .flat_map(|column| {
            let start = column.byte_range().0 as usize;
            start..start + HEADER_WINDOW
        })
        .collect()
}

const HEADER_WINDOW: usize = 40;

const CHECKS: [&str; 5] = [
    "invalid page size",
    "invalid page value count",
    "invalid v2 level byte length",
    "negative compressed page size",
    "unsupported page type",
];

fn convert(path: &Path) -> Result<(), iqleb_core::IqlebError> {
    let options = options_for(OutputFormat::Csv);
    iqleb_core::convert(path, &path.with_extension("csv"), &options, |_| {}).map(|_| ())
}

fn reframed(bytes: &[u8], edit: impl FnOnce(&mut Vec<ColumnChunkMetaData>)) -> Vec<u8> {
    parquet_footer::reframed(bytes, |metadata| {
        let mut groups = metadata.row_groups().to_vec();
        let mut columns = groups[0].columns().to_vec();
        edit(&mut columns);
        groups[0] = groups[0]
            .clone()
            .into_builder()
            .set_column_metadata(columns)
            .build()
            .unwrap();
        ParquetMetaData::new(metadata.file_metadata().clone(), groups)
    })
}

#[test]
fn every_damaged_page_header_check_is_refused_as_a_damaged_page_header() {
    let dir = tempfile::tempdir().unwrap();
    let mut seen = BTreeSet::new();
    for version in [WriterVersion::PARQUET_1_0, WriterVersion::PARQUET_2_0] {
        let original = bytes(version);
        for offset in header_offsets(&original) {
            for xor in [0x01u8, 0x10, 0x80, 0xFF] {
                let mut damaged = original.clone();
                damaged[offset] ^= xor;
                let path = common::write_file(dir.path(), "bad.parquet", &damaged);
                let Err(error) = convert(&path) else { continue };
                let Some(message) =
                    field(&error, "innerMessage").filter(|m| CHECKS.contains(&m.as_str()))
                else {
                    continue;
                };
                assert_eq!(error.kind(), "invalid-data", "{error}");
                assert!(
                    error
                        .to_string()
                        .ends_with("expected Parquet: a page header is damaged"),
                    "{error}"
                );
                seen.insert(message);
            }
        }
    }
    assert_eq!(
        seen,
        CHECKS
            .iter()
            .map(|check| check.to_string())
            .collect::<BTreeSet<_>>()
    );
}

#[test]
fn a_chunk_that_points_outside_the_file_is_refused_as_a_damaged_footer() {
    let dir = tempfile::tempdir().unwrap();
    let original = bytes(WriterVersion::PARQUET_1_0);
    let damaged = reframed(&original, |columns| {
        columns[0] = columns[0]
            .clone()
            .into_builder()
            .set_data_page_offset(1 << 40)
            .build()
            .unwrap();
    });
    let path = common::write_file(dir.path(), "outside.parquet", &damaged);
    let error = convert(&path).unwrap_err();
    assert_eq!(error.kind(), "invalid-data", "{error}");
    assert!(
        error
            .to_string()
            .ends_with("expected Parquet: the footer is damaged"),
        "{error}"
    );
}

fn chunk_ending_at(bytes: &[u8], beyond_file_end: i64) -> Vec<u8> {
    let mut size = bytes.len() as i64;
    for _ in 0..4 {
        let out = reframed(bytes, |columns| {
            let last = columns.len() - 1;
            let start = columns[last].byte_range().0 as i64;
            columns[last] = columns[last]
                .clone()
                .into_builder()
                .set_total_compressed_size(size + beyond_file_end - start)
                .build()
                .unwrap();
        });
        if out.len() as i64 == size {
            return out;
        }
        size = out.len() as i64;
    }
    panic!("footer length did not settle");
}

#[test]
fn a_chunk_size_reaching_the_end_of_the_file_or_past_it_converts_when_its_pages_are_intact() {
    let dir = tempfile::tempdir().unwrap();
    let original = bytes(WriterVersion::PARQUET_1_0);
    for beyond_file_end in [0, 1] {
        let name = format!("end{beyond_file_end}.parquet");
        let stated = chunk_ending_at(&original, beyond_file_end);
        let path = common::write_file(dir.path(), &name, stated);
        convert(&path).unwrap();
    }
}

#[test]
fn a_damaged_page_header_in_any_row_group_is_refused_as_a_damaged_page_header() {
    let dir = tempfile::tempdir().unwrap();
    let original = in_row_groups(WriterVersion::PARQUET_1_0, 10);
    let metadata =
        ParquetMetaDataReader::decode_metadata(&original[footer_range(&original)]).unwrap();
    assert_eq!(metadata.row_groups().len(), 4);
    let reference = common::write_file(dir.path(), "ref.parquet", &original);
    convert(&reference).unwrap();
    for (index, group) in metadata.row_groups().iter().enumerate() {
        let start = group.columns()[0].byte_range().0 as usize;
        let mut refused = 0;
        for offset in start..start + HEADER_WINDOW {
            for xor in [0x01u8, 0x10, 0x80, 0xFF] {
                let mut damaged = original.clone();
                damaged[offset] ^= xor;
                let path = common::write_file(dir.path(), "bad.parquet", &damaged);
                let Err(error) = convert(&path) else { continue };
                if error
                    .to_string()
                    .ends_with("expected Parquet: a page header is damaged")
                {
                    refused += 1;
                }
            }
        }
        assert!(refused > 0, "row group {index}");
    }
}
