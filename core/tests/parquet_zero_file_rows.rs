use crate::common::parquet_footer::{csv_of, refusal_of, with_file_rows};
use parquet::basic::Compression;
use parquet::data_type::{ByteArray, ByteArrayType, Int32Type, Int64Type};
use parquet::file::properties::WriterProperties;
use parquet::file::writer::SerializedFileWriter;
use parquet::schema::parser::parse_message_type;
use std::sync::Arc;

const LEGACY_WRITER: &str =
    "parquet-rs version 0.3.0 (build b45ce7cba2199f22d93269c150d8a83916c69b5e)";

const SCHEMA: &str = "message user {
    required int32 id;
    optional group phoneNumbers {
        repeated group phone {
            required int64 number;
            optional binary kind (UTF8);
        }
    }
}";

fn repeated_group_bytes(created_by: &str) -> Vec<u8> {
    let schema = Arc::new(parse_message_type(SCHEMA).unwrap());
    let properties = WriterProperties::builder()
        .set_created_by(created_by.to_string())
        .set_compression(Compression::UNCOMPRESSED)
        .set_dictionary_enabled(false)
        .build();
    let mut bytes = Vec::new();
    let mut writer = SerializedFileWriter::new(&mut bytes, schema, Arc::new(properties)).unwrap();
    let mut group = writer.next_row_group().unwrap();
    let mut column = group.next_column().unwrap().unwrap();
    column
        .typed::<Int32Type>()
        .write_batch(&[1, 2], None, None)
        .unwrap();
    column.close().unwrap();
    let mut column = group.next_column().unwrap().unwrap();
    column
        .typed::<Int64Type>()
        .write_batch(&[10, 20], Some(&[2, 2, 1]), Some(&[0, 1, 0]))
        .unwrap();
    column.close().unwrap();
    let mut column = group.next_column().unwrap().unwrap();
    column
        .typed::<ByteArrayType>()
        .write_batch(&[ByteArray::from("a")], Some(&[3, 2, 1]), Some(&[0, 1, 0]))
        .unwrap();
    column.close().unwrap();
    group.close().unwrap();
    writer.close().unwrap();
    bytes
}

#[test]
fn a_legacy_writer_that_recorded_no_file_total_is_read_from_its_row_groups() {
    let bytes = with_file_rows(&repeated_group_bytes(LEGACY_WRITER), 2, 0);
    let csv = csv_of(&bytes).unwrap();
    assert_eq!(
        csv,
        "id,phoneNumbers\n1,\"{\"\"phone\"\":[{\"\"number\"\":10,\"\"kind\"\":\"\"a\"\"},{\"\"number\"\":20,\"\"kind\"\":null}]}\"\n2,\"{\"\"phone\"\":[]}\"\n"
    );
}

#[test]
fn a_zero_file_total_from_any_other_writer_is_still_a_damaged_footer() {
    let bytes = with_file_rows(&repeated_group_bytes("parquet-rs version 59.3.0"), 2, 0);
    assert!(refusal_of(&bytes).ends_with("expected Parquet: the footer is damaged"));
}

#[test]
fn a_legacy_writer_with_a_wrong_nonzero_file_total_is_still_a_damaged_footer() {
    let bytes = with_file_rows(&repeated_group_bytes(LEGACY_WRITER), 2, 3);
    assert!(refusal_of(&bytes).ends_with("expected Parquet: the footer is damaged"));
}
