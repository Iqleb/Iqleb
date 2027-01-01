use arrow::array::{ArrayRef, ListArray, RecordBatch, StringArray};
use arrow::buffer::{Buffer, OffsetBuffer};
use arrow::datatypes::{DataType, Field};
use std::sync::Arc;

use super::invalid_text;

#[allow(unsafe_code)]
fn unvalidated(pieces: &[&[u8]]) -> StringArray {
    let offsets = OffsetBuffer::from_lengths(pieces.iter().map(|piece| piece.len()));
    unsafe { StringArray::new_unchecked(offsets, Buffer::from(pieces.concat()), None) }
}

fn place(column: ArrayRef) -> Option<usize> {
    let batch = RecordBatch::try_from_iter([("s", column)]).unwrap();
    invalid_text(&batch).map(|(_, row)| row)
}

fn lists(lengths: &[usize], pieces: &[&[u8]]) -> ArrayRef {
    Arc::new(ListArray::new(
        Arc::new(Field::new_list_field(DataType::Utf8, true)),
        OffsetBuffer::from_lengths(lengths.iter().copied()),
        Arc::new(unvalidated(pieces)),
        None,
    ))
}

#[test]
fn a_character_split_between_two_rows_is_placed_where_it_starts() {
    let flat = |pieces: &[&[u8]]| place(Arc::new(unvalidated(pieces)));
    assert_eq!(flat(&[b"a", b"b\xc3", b"\xa9z", b"c"]), Some(1));
    assert_eq!(flat(&[b"a", b"\xc3", b"", b"\xa9"]), Some(1));
    assert_eq!(flat(&[b"a", b"\xf0", b"\x9f", b"\x98", b"\x80"]), Some(1));
    assert_eq!(
        place(lists(&[2, 1, 2], &[b"a", b"a", b"b\xc3", b"\xa9", b"z"])),
        Some(1)
    );
}

#[test]
fn a_character_split_inside_one_list_row_is_placed_on_that_row() {
    let pieces: [&[u8]; 5] = [b"a", b"a", b"b\xc3", b"\xa9", b"z"];
    assert_eq!(place(lists(&[2, 2, 1], &pieces)), Some(1));
}

#[test]
fn whole_characters_have_no_place() {
    assert_eq!(place(lists(&[1, 1], &["é".as_bytes(), b"z"])), None);
}
