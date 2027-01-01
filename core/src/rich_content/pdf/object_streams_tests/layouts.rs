use super::support::*;
use super::*;

fn one_member_streams() -> (Vec<u8>, Vec<(u32, u32)>) {
    let mut objects = Vec::new();
    let mut numbers = Vec::new();
    for (stream, (number, body)) in (20u32..).zip(tree_members()) {
        objects.extend_from_slice(&object_stream(stream, &[(number, body)], false));
        numbers.push((number, stream));
    }
    (objects, numbers)
}

fn converts(data: &[u8]) {
    document_text(data, &ProcessingLimits::default()).expect("converts");
}

#[test]
fn a_one_byte_index_field_with_two_byte_stream_numbers_is_read() {
    let entries = vec![
        [0, 0, 255],
        [2, OBJECT_STREAM.into(), 0],
        [2, OBJECT_STREAM.into(), 1],
        [2, OBJECT_STREAM.into(), 2],
        [1, 9, 0],
        [2, OBJECT_STREAM.into(), 3],
    ];
    let xref = xref_stream_raw(XREF_STREAM, [1, 2, 1], &[(0, 6)], &entries, false);
    let streams = object_stream(OBJECT_STREAM, &tree_members(), false);
    converts(&assemble_with_xref("Hello", &streams, &xref));
}

#[test]
fn a_cross_reference_stream_without_an_index_field_reads_index_zero() {
    let (streams, numbers) = one_member_streams();
    let mut entries = vec![[0, 0, 0]; 6];
    for (number, stream) in numbers {
        entries[number as usize] = [2, stream.into(), 0];
    }
    entries[4] = [1, 9, 0];
    let xref = xref_stream_raw(XREF_STREAM, [1, 3, 0], &[(0, 6)], &entries, false);
    converts(&assemble_with_xref("Hello", &streams, &xref));
}

#[test]
fn several_index_subsections_number_their_entries_from_each_start() {
    let streams = object_stream(OBJECT_STREAM, &tree_members(), false);
    let entries = vec![
        [0, 0, 255],
        [2, OBJECT_STREAM.into(), 0],
        [2, OBJECT_STREAM.into(), 1],
        [2, OBJECT_STREAM.into(), 2],
        [2, OBJECT_STREAM.into(), 3],
    ];
    let xref = xref_stream_raw(
        XREF_STREAM,
        [1, 3, 2],
        &[(0, 3), (3, 1), (5, 1)],
        &entries,
        false,
    );
    converts(&assemble_with_xref("Hello", &streams, &xref));
    let wrong = xref_stream_raw(
        XREF_STREAM,
        [1, 3, 2],
        &[(0, 3), (4, 1), (5, 1)],
        &entries,
        false,
    );
    refused_with(
        &assemble_with_xref("Hello", &streams, &wrong),
        "which does not hold that object",
    );
}

#[test]
fn a_png_predicted_cross_reference_stream_is_read() {
    let streams = object_stream(OBJECT_STREAM, &tree_members(), true);
    let entries = vec![
        [0, 0, 255],
        [2, OBJECT_STREAM.into(), 0],
        [2, OBJECT_STREAM.into(), 1],
        [2, OBJECT_STREAM.into(), 2],
        [1, 9, 0],
        [2, OBJECT_STREAM.into(), 3],
    ];
    let xref = xref_stream_raw(XREF_STREAM, [1, 3, 2], &[(0, 6)], &entries, true);
    converts(&assemble_with_xref("Hello", &streams, &xref));
    let mut broken = entries.clone();
    broken[3] = [2, OBJECT_STREAM.into(), 1];
    let xref = xref_stream_raw(XREF_STREAM, [1, 3, 2], &[(0, 6)], &broken, true);
    refused_with(
        &assemble_with_xref("Hello", &streams, &xref),
        "which does not hold that object",
    );
}
