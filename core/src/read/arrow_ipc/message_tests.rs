use arrow::ipc::root_as_message;
use std::borrow::Cow;

use super::message::{count_slots, field, flatbuffer};

fn fixture(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/tests/fixtures/arrow-polars-shifted-metadata/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(path).unwrap()
}

fn message(data: &[u8], index: usize) -> &[u8] {
    let at = (8..data.len())
        .step_by(8)
        .filter(|&at| data[at..at + 4] == [0xff; 4])
        .nth(index)
        .unwrap();
    let length = i32::from_le_bytes(data[at + 4..at + 8].try_into().unwrap()) as usize;
    &data[at..at + 8 + length]
}

#[test]
fn a_message_with_aligned_counts_is_borrowed_unchanged() {
    let data = fixture("pyarrow_string_view.arrow");
    let bytes = flatbuffer(message(&data, 1), message(&data, 1).len(), &[]).unwrap();
    assert!(matches!(bytes, Cow::Borrowed(_)));
    assert_eq!(
        root_as_message(&bytes)
            .unwrap()
            .header_as_record_batch()
            .unwrap()
            .length(),
        3
    );
    assert_eq!(entries(&bytes).len(), 1);
}

#[test]
fn a_message_with_misaligned_counts_is_copied_and_the_copy_verifies() {
    let data = fixture("polars_1_27_one_string.arrow");
    let bytes = flatbuffer(message(&data, 1), message(&data, 1).len(), &[]).unwrap();
    assert!(matches!(bytes, Cow::Owned(_)));
    assert!(root_as_message(&message(&data, 1)[8..]).is_err());
    let batch = root_as_message(&bytes).unwrap();
    let batch = batch.header_as_record_batch().unwrap();
    assert_eq!(batch.length(), 1);
    assert_eq!(batch.variadicBufferCounts().unwrap().len(), 1);
}

#[test]
fn a_message_without_counts_is_never_copied() {
    let data = fixture("polars_1_27_without_views.arrow");
    let bytes = flatbuffer(message(&data, 1), message(&data, 1).len(), &[]).unwrap();
    assert!(matches!(bytes, Cow::Borrowed(_)));
}

#[test]
fn the_copy_places_the_counts_on_an_eight_byte_boundary_with_minimal_padding() {
    let data = fixture("polars_1_27_one_string.arrow");
    for trailing in 0..8 {
        let mut framed = message(&data, 1).to_vec();
        framed.resize(framed.len() + trailing, 0);
        let length = framed.len();
        framed.extend_from_slice(&[0xff; 5]);
        let original = length - 8;
        let bytes = flatbuffer(&framed, length, &[]).unwrap();
        assert!(matches!(bytes, Cow::Owned(_)));
        let padding = bytes.len() - 8 - 4 - original;
        assert!((0..8).contains(&padding), "{trailing}: {padding}");
        assert!(bytes[original..original + padding].iter().all(|&b| b == 0));
        assert_eq!((original + padding + 4) % 8, 0, "{trailing}");
        assert_eq!(entries(&bytes).len(), 1);
    }
}

#[test]
fn a_vtable_shorter_than_the_field_index_has_no_such_field() {
    let mut bytes = vec![0; 16];
    bytes[0..2].copy_from_slice(&5u16.to_le_bytes());
    bytes[4..8].copy_from_slice(&4i32.to_le_bytes());
    bytes[4..6].copy_from_slice(&4u16.to_le_bytes());
    assert_eq!(field(&bytes, 4, 0), None);
    bytes[0..2].copy_from_slice(&6u16.to_le_bytes());
    assert_eq!(field(&bytes, 4, 0), Some(8));
}

#[test]
fn a_zero_vtable_entry_is_an_absent_field() {
    let mut bytes = vec![0; 16];
    bytes[0..2].copy_from_slice(&6u16.to_le_bytes());
    bytes[8..12].copy_from_slice(&8i32.to_le_bytes());
    assert_eq!(field(&bytes, 8, 0), None);
}

#[test]
fn a_back_offset_of_i32_min_is_no_field_instead_of_an_overflow() {
    let mut bytes = vec![0; 16];
    bytes[4..8].copy_from_slice(&i32::MIN.to_le_bytes());
    assert_eq!(field(&bytes, 4, 0), None);
}

fn entries(bytes: &[u8]) -> Vec<i64> {
    let batch = root_as_message(bytes).unwrap();
    batch
        .header_as_record_batch()
        .unwrap()
        .variadicBufferCounts()
        .unwrap()
        .iter()
        .collect()
}

#[test]
fn count_slots_marks_dictionary_fields_among_view_fields_in_depth_first_order() {
    let data = fixture("polars_1_0_cat_str.arrow");
    let footer = arrow::ipc::root_as_footer(super::tests::footer_bytes(&data)).unwrap();
    assert_eq!(count_slots(footer.schema()), [true, false]);
    assert_eq!(count_slots(None), Vec::<bool>::new());
}

#[test]
fn the_entries_of_dictionary_fields_are_dropped_from_a_polars_1_0_record_batch() {
    let data = fixture("polars_1_0_cat_str.arrow");
    let slots = [true, false];
    let original = message(&data, 2);
    let kept = flatbuffer(original, original.len(), &slots).unwrap();
    assert!(matches!(kept, Cow::Owned(_)));
    assert_eq!(entries(&kept), [1]);
    let untouched = flatbuffer(original, original.len(), &[false, false]).unwrap();
    assert_eq!(entries(&untouched).len(), 2);
    let other = flatbuffer(original, original.len(), &[true, false, false]).unwrap();
    assert_eq!(entries(&other).len(), 2);
}

#[test]
fn a_dictionary_batch_keeps_every_count_even_when_the_slots_match() {
    let data = fixture("polars_1_0_cat_str.arrow");
    let dictionary = message(&data, 1);
    let bytes = flatbuffer(dictionary, dictionary.len(), &[true]).unwrap();
    let batch = root_as_message(&bytes).unwrap();
    let batch = batch.header_as_dictionary_batch().unwrap().data().unwrap();
    assert_eq!(batch.variadicBufferCounts().unwrap().len(), 1);
}

#[test]
fn counts_longer_than_the_slot_list_are_not_the_polars_1_0_shape() {
    let data = fixture("polars_1_0_cat_str.arrow");
    let original = message(&data, 2);
    let bytes = flatbuffer(original, original.len(), &[true]).unwrap();
    assert_eq!(entries(&bytes).len(), 2);
}

#[test]
fn slots_never_change_a_dictionary_batch_and_always_change_a_matching_record_batch() {
    let dictionaries = [
        ("polars_1_0_cat_str.arrow", 1),
        ("polars_1_0_cat_str_multi.arrow", 1),
        ("polars_1_0_list_cat.arrow", 1),
    ];
    for (name, index) in dictionaries {
        let data = fixture(name);
        let original = message(&data, index);
        let without = flatbuffer(original, original.len(), &[]).unwrap();
        let with = flatbuffer(original, original.len(), &[true]).unwrap();
        assert_eq!(without, with, "{name}");
    }
    let records = [
        ("polars_1_0_cat_str.arrow", 2, vec![true, false]),
        ("polars_1_0_list_cat.arrow", 2, vec![true]),
        ("polars_1_0_cat_str_multi.arrow", 3, vec![true, false]),
    ];
    for (name, index, slots) in records {
        let data = fixture(name);
        let original = message(&data, index);
        let without = flatbuffer(original, original.len(), &[]).unwrap();
        let with = flatbuffer(original, original.len(), &slots).unwrap();
        assert_ne!(without, with, "{name}");
    }
}
