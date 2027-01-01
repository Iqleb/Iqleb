use super::super::check_footer_metadata;
use super::super::footer::MAGIC;
use std::fs::File;

fn verdict(bytes: &[u8]) -> Result<(), &'static str> {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("guard_test.parquet");
    std::fs::write(&path, bytes).expect("write");
    let mut file = File::open(&path).unwrap();
    check_footer_metadata(&path, &mut file).map_err(|error| error.kind())
}

fn footer_verdict(metadata: &[u8]) -> Result<(), &'static str> {
    let length = (metadata.len() as u32).to_le_bytes();
    verdict(&[metadata, &length, &MAGIC].concat())
}

#[test]
fn a_file_shorter_than_the_footer_passes_through() {
    assert_eq!(verdict(b"short"), Ok(()));
}

#[test]
fn wrong_magic_passes_through() {
    let mut bytes = vec![0u8; 16];
    bytes[8..12].copy_from_slice(&0u32.to_le_bytes());
    bytes[12..16].copy_from_slice(b"NOPE");
    assert_eq!(verdict(&bytes), Ok(()));
}

#[test]
fn a_metadata_length_past_the_file_start_passes_through() {
    let mut bytes = vec![0u8; 16];
    bytes[8..12].copy_from_slice(&1_000_000u32.to_le_bytes());
    bytes[12..16].copy_from_slice(&MAGIC);
    assert_eq!(verdict(&bytes), Ok(()));
}

#[test]
fn an_empty_struct_metadata_blob_passes() {
    let metadata = [0x00u8];
    assert_eq!(footer_verdict(&metadata), Ok(()));
}

#[test]
fn a_non_utf8_string_typed_field_is_not_rejected_for_its_content() {
    let mut metadata = vec![0x68u8, 0x04, 0x80, 0xDC, 0x2A, 0xEA];
    metadata.push(0x00);
    assert_eq!(footer_verdict(&metadata), Ok(()));
}

#[test]
fn a_list_declaring_more_elements_than_the_blob_holds_is_rejected() {
    let mut metadata = vec![0x19u8, 0xFC, 0xC0, 0x84, 0xD6, 0x17];
    metadata.push(0x00);
    assert_eq!(footer_verdict(&metadata), Err("invalid-data"));
}

#[test]
fn a_declared_count_that_overflows_i32_is_rejected() {
    let mut metadata = vec![0x19u8, 0xFC, 0x80, 0x80, 0x80, 0x80, 0x08];
    metadata.push(0x00);
    assert_eq!(footer_verdict(&metadata), Err("invalid-data"));
}

#[test]
fn an_overlong_varint_is_rejected() {
    let mut metadata = vec![0x19u8, 0xFC];
    metadata.extend(std::iter::repeat_n(0xFFu8, 10));
    metadata.push(0x00);
    assert_eq!(footer_verdict(&metadata), Err("invalid-data"));
}

#[test]
fn a_footer_nested_deeper_than_the_walk_depth_is_rejected() {
    let mut metadata = vec![0x1Cu8; 70];
    metadata.push(0x13);
    metadata.push(0x00);
    metadata.extend(std::iter::repeat_n(0x00u8, 71));
    assert_eq!(footer_verdict(&metadata), Err("invalid-data"));
}

#[test]
fn a_footer_nested_to_a_moderate_depth_passes() {
    let mut metadata = vec![0x9Cu8];
    metadata.extend(std::iter::repeat_n(0x1Cu8, 30));
    metadata.push(0x13);
    metadata.push(0x00);
    metadata.extend(std::iter::repeat_n(0x00u8, 31));
    metadata.push(0x00);
    assert_eq!(footer_verdict(&metadata), Ok(()));
}

#[test]
fn a_footer_whose_structure_ends_early_is_rejected() {
    let mut metadata = vec![0x25, 0x02, 0x00];
    metadata.extend_from_slice(&[0x19, 0xff, 0xff, 0xff, 0x7f]);

    assert_eq!(footer_verdict(&metadata), Err("invalid-data"));
}

#[test]
fn the_real_people_fixture_passes() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/people.parquet");
    let mut file = File::open(&path).unwrap();
    assert!(check_footer_metadata(&path, &mut file).is_ok());
}

#[test]
fn a_footer_declaring_row_groups_as_i08_is_rejected_by_the_walk() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fuzz/corpus/parquet_read/footer_field4_i08_oom");
    let mut file = File::open(&path).unwrap();
    let err = check_footer_metadata(&path, &mut file).expect_err("must reject");
    assert_eq!(err.kind(), "invalid-data");
}
