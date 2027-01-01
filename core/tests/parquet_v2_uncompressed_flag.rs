use crate::common::parquet_footer::{
    csv_of, decoded, encoded, footer_range, parquet_bytes, refusal_of, Thrift,
};
use arrow::array::{Float64Array, Int32Array, RecordBatch, StringArray};
use parquet::basic::Compression;
use parquet::file::properties::{WriterProperties, WriterVersion};
use std::sync::Arc;

const PYARROW_2_0: &str = "parquet-cpp version 1.5.1-SNAPSHOT";

fn v2_bytes(compression: Compression) -> Vec<u8> {
    let columns: Vec<(&str, arrow::array::ArrayRef)> = vec![
        (
            "col1",
            Arc::new(Int32Array::from_iter_values((0..400).map(|i| i / 100))),
        ),
        (
            "col2",
            Arc::new(StringArray::from_iter_values(
                (0..400).map(|i| ["a", "b"][i / 200]),
            )),
        ),
        (
            "col3",
            Arc::new(Float64Array::from_iter_values(
                (0..400).map(|i| (i / 50) as f64),
            )),
        ),
    ];
    let batch = RecordBatch::try_from_iter(columns).unwrap();
    let properties = WriterProperties::builder()
        .set_writer_version(WriterVersion::PARQUET_2_0)
        .set_compression(compression)
        .set_dictionary_enabled(false)
        .build();
    parquet_bytes(&batch, Some(properties))
}

fn flagged_uncompressed(bytes: &[u8], writer: &str) -> Vec<u8> {
    let (mut footer, _) = decoded(&bytes[footer_range(bytes)]);
    let mut out = b"PAR1".to_vec();
    let columns = match footer.field(4).item(0).field(1) {
        Thrift::List(_, columns) => columns.len(),
        _ => unreachable!(),
    };
    for index in 0..columns {
        let chunk = footer.field(4).item(0).field(1).item(index);
        let start = chunk.field(3).field(9).int() as usize;
        let size = chunk.field(3).field(7).int() as usize;
        let (mut header, header_len) = decoded(&bytes[start..]);
        header.field(8).set(7, Thrift::Bool(false));
        let new_start = out.len();
        out.extend_from_slice(&encoded(&header));
        out.extend_from_slice(&bytes[start + header_len..start + size]);
        let new_size = out.len() - new_start;
        let meta = chunk.field(3);
        meta.set(9, Thrift::I64(new_start as i64));
        meta.set(7, Thrift::I64(new_size as i64));
        let uncompressed = meta.field(6).int() + new_size as i64 - size as i64;
        meta.set(6, Thrift::I64(uncompressed));
        chunk.set(2, Thrift::I64((new_start + new_size) as i64));
    }
    footer.set(6, Thrift::Binary(writer.as_bytes().to_vec()));
    let encoded_footer = encoded(&footer);
    out.extend_from_slice(&encoded_footer);
    out.extend_from_slice(&(encoded_footer.len() as u32).to_le_bytes());
    out.extend_from_slice(b"PAR1");
    out
}

#[test]
fn pages_a_pre_3_0_writer_compressed_despite_the_uncompressed_flag_are_decompressed() {
    let bytes = v2_bytes(Compression::SNAPPY);
    let expected = csv_of(&bytes).unwrap();
    assert_eq!(
        csv_of(&flagged_uncompressed(&bytes, PYARROW_2_0)).unwrap(),
        expected
    );
}

#[test]
fn truly_uncompressed_pages_of_that_writer_are_unaffected() {
    let bytes = v2_bytes(Compression::UNCOMPRESSED);
    let expected = csv_of(&bytes).unwrap();
    assert_eq!(
        csv_of(&flagged_uncompressed(&bytes, PYARROW_2_0)).unwrap(),
        expected
    );
}

#[test]
fn the_same_flag_from_any_other_writer_is_still_a_damaged_page() {
    let bytes = flagged_uncompressed(&v2_bytes(Compression::SNAPPY), "parquet-rs version 59.3.0");
    assert!(refusal_of(&bytes).ends_with("expected Parquet: a data page is damaged"));
}

#[test]
fn a_parquet_cpp_arrow_writer_is_not_the_one_that_ignored_the_flag() {
    let bytes = flagged_uncompressed(
        &v2_bytes(Compression::SNAPPY),
        "parquet-cpp-arrow version 3.0.0",
    );
    assert!(refusal_of(&bytes).ends_with("expected Parquet: a data page is damaged"));
}
