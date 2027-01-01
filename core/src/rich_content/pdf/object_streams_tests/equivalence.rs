use super::support::*;
use super::*;

#[test]
fn objects_in_an_object_stream_convert_like_top_level_objects() {
    let plain = document_text(
        &plain_pdf("Hello object streams"),
        &ProcessingLimits::default(),
    )
    .expect("plain file converts");
    assert!(plain.contains("Hello object streams"));
    for flated in [false, true] {
        let compressed = compressed_pdf("Hello object streams", flated);
        let text = document_text(&compressed, &ProcessingLimits::default())
            .unwrap_or_else(|error| panic!("flated {flated}: {error}"));
        assert_eq!(text, plain, "flated {flated}");
    }
}

#[test]
fn an_object_stream_without_any_cross_reference_entries_still_joins_the_table() {
    let data = assemble(
        "No entries",
        &object_stream(OBJECT_STREAM, &tree_members(), false),
        &xref_entries(&[]),
        false,
        "",
    );
    let text = document_text(&data, &ProcessingLimits::default()).expect("converts");
    assert!(text.contains("No entries"));
}

#[test]
fn an_object_stream_may_hold_non_dictionary_objects() {
    let mut members = tree_members();
    members.push((8, "[1 2 3]".to_owned()));
    members.push((9, "42".to_owned()));
    let data = compressed_with(&members, &tree_compressed());
    document_text(&data, &ProcessingLimits::default()).expect("array and number members");
}

#[test]
fn files_without_an_object_stream_ignore_their_cross_reference_stream() {
    let mut data = plain_pdf("Plain");
    data.extend_from_slice(&xref_stream(
        XREF_STREAM,
        &xref_entries(&[(1, 99, 0)]),
        false,
        "",
    ));
    let text = document_text(&data, &ProcessingLimits::default()).expect("converts");
    assert!(text.contains("Plain"));
}
