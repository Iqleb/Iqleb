use super::super::footer::{footer_metadata_region, MAGIC};
use super::super::row_groups::{footer_with_row_groups, row_group_list};
use super::support::zigzag;
use crate::IqlebError;
use arrow::array::{ArrayRef, RecordBatch};
use parquet::arrow::ArrowWriter;
use parquet::file::metadata::{
    FileMetaData, ParquetMetaDataBuilder, ParquetMetaDataReader, ParquetMetaDataWriter,
    RowGroupMetaData,
};
use std::fs::File;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn zigzag_varint(value: i64) -> Vec<u8> {
    let mut out = Vec::new();
    zigzag(value, &mut out);
    out
}

fn many_row_groups(dir: &Path, groups: usize, copies: usize, declared: Option<&[u8]>) -> PathBuf {
    let source = dir.join("source.parquet");
    let values: ArrayRef = Arc::new(arrow::array::Int64Array::from_iter_values(0..groups as i64));
    let batch = RecordBatch::try_from_iter([("a", values)]).unwrap();
    let props = parquet::file::properties::WriterProperties::builder()
        .set_max_row_group_row_count(Some(1))
        .build();
    let mut writer =
        ArrowWriter::try_new(File::create(&source).unwrap(), batch.schema(), Some(props)).unwrap();
    for row in 0..batch.num_rows() {
        writer.write(&batch.slice(row, 1)).unwrap();
    }
    writer.close().unwrap();
    let bytes = std::fs::read(&source).unwrap();
    let region = footer_metadata_region(&bytes).unwrap();
    let list = row_group_list(region).unwrap().unwrap();
    let elements: Vec<Range<usize>> = (0..copies).flat_map(|_| list.elements.clone()).collect();
    let mut footer = footer_with_row_groups(region, &list, &elements);
    let old_rows = zigzag_varint(groups as i64);
    let at = list.field_end - 1 - old_rows.len();
    assert_eq!(footer[at..at + old_rows.len()], old_rows[..]);
    footer.splice(
        at..at + old_rows.len(),
        zigzag_varint((groups * copies) as i64),
    );
    if let Some(count) = declared {
        let at =
            list.field_end - old_rows.len() + zigzag_varint((groups * copies) as i64).len() + 1;
        let old = footer[at..].iter().position(|b| b & 0x80 == 0).unwrap() + 1;
        footer.splice(at..at + old, count.iter().copied());
    }
    let mut out = bytes[..bytes.len() - 8 - region.len()].to_vec();
    out.extend_from_slice(&footer);
    out.extend_from_slice(&(footer.len() as u32).to_le_bytes());
    out.extend_from_slice(&MAGIC);
    let path = dir.join("many.parquet");
    std::fs::write(&path, out).unwrap();
    path
}

fn distinct_row_groups(dir: &Path, groups: usize, copies: usize) -> PathBuf {
    let source = many_row_groups(dir, groups, 1, None);
    let bytes = std::fs::read(&source).unwrap();
    let region = footer_metadata_region(&bytes).unwrap();
    let data_end = bytes.len() - 8 - region.len();
    let metadata = ParquetMetaDataReader::decode_metadata(region).unwrap();
    let span = (data_end - MAGIC.len()) as i64;
    let row_groups: Vec<RowGroupMetaData> = (0..copies as i64)
        .flat_map(|copy| {
            let metadata = &metadata;
            metadata.row_groups().iter().map(move |group| {
                let columns = group
                    .columns()
                    .iter()
                    .map(|column| {
                        let mut builder = column
                            .clone()
                            .into_builder()
                            .set_data_page_offset(column.data_page_offset() + copy * span);
                        if let Some(at) = column.dictionary_page_offset() {
                            builder = builder.set_dictionary_page_offset(Some(at + copy * span));
                        }
                        builder.build().unwrap()
                    })
                    .collect();
                RowGroupMetaData::builder(group.schema_descr_ptr())
                    .set_num_rows(group.num_rows())
                    .set_column_metadata(columns)
                    .build()
                    .unwrap()
            })
        })
        .collect();
    let file_metadata = metadata.file_metadata();
    let file_metadata = FileMetaData::new(
        file_metadata.version(),
        file_metadata.num_rows() * copies as i64,
        file_metadata.created_by().map(str::to_owned),
        file_metadata.key_value_metadata().cloned(),
        file_metadata.schema_descr_ptr(),
        None,
    );
    let rebuilt = ParquetMetaDataBuilder::new(file_metadata)
        .set_row_groups(row_groups)
        .build();
    let mut out = bytes[..data_end].to_vec();
    for _ in 1..copies {
        out.extend_from_slice(&bytes[MAGIC.len()..data_end]);
    }
    ParquetMetaDataWriter::new(&mut out, &rebuilt)
        .finish()
        .unwrap();
    let path = dir.join("distinct.parquet");
    std::fs::write(&path, out).unwrap();
    path
}

fn read_ids(input: &Path) -> Result<(Option<u64>, Vec<i64>), IqlebError> {
    let source = crate::read::parquet::open(input)?;
    let total = source.total_rows;
    let mut ids = Vec::new();
    for batch in source.batches {
        let batch = batch?;
        let column = batch
            .column(0)
            .as_any()
            .downcast_ref::<arrow::array::Int64Array>()
            .unwrap();
        ids.extend(column.values().iter().copied());
    }
    Ok((total, ids))
}

#[test]
fn a_file_with_more_than_32768_row_groups_reads_all_rows() {
    for (groups, copies) in [(16_384, 2), (16_385, 2), (20_000, 2), (21_846, 3)] {
        let dir = tempfile::tempdir().unwrap();
        let path = distinct_row_groups(dir.path(), groups, copies);
        let (total, ids) = read_ids(&path).unwrap();
        assert_eq!(total, Some((groups * copies) as u64));
        assert_eq!(ids.len(), groups * copies);
        assert_eq!(ids[0], 0);
        assert_eq!(ids[groups], 0);
        assert_eq!(ids[groups * copies - 1], groups as i64 - 1);
    }
}

#[test]
fn a_footer_declaring_billions_of_row_groups_is_refused_quickly() {
    let dir = tempfile::tempdir().unwrap();
    let path = many_row_groups(dir.path(), 20_000, 2, Some(&[0xFF, 0xFF, 0xFF, 0xFF, 0x07]));
    let started = std::time::Instant::now();
    assert!(read_ids(&path).is_err());
    assert!(started.elapsed() < std::time::Duration::from_secs(10));
}

#[test]
fn a_truncated_oversized_footer_is_refused_quickly() {
    let dir = tempfile::tempdir().unwrap();
    let path = many_row_groups(dir.path(), 20_000, 2, None);
    let bytes = std::fs::read(&path).unwrap();
    let region_len =
        u32::from_le_bytes(bytes[bytes.len() - 8..bytes.len() - 4].try_into().unwrap()) as usize;
    let keep = region_len - 4096;
    let mut cut = bytes[..bytes.len() - 8 - 4096].to_vec();
    cut.extend_from_slice(&(keep as u32).to_le_bytes());
    cut.extend_from_slice(&MAGIC);
    std::fs::write(&path, cut).unwrap();
    let started = std::time::Instant::now();
    assert!(read_ids(&path).is_err());
    assert!(started.elapsed() < std::time::Duration::from_secs(10));
}
