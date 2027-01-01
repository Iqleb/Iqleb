use super::support::*;
use super::*;

fn converts_with(candidate: &[u8]) {
    let mut streams = candidate.to_vec();
    streams.extend_from_slice(&object_stream(9, &tree_members(), false));
    let data = assemble("Hello", &streams, &xref_entries(&[]), false, "");
    document_text(&data, &ProcessingLimits::default()).expect("converts");
}

fn tree_bodies() -> String {
    tree_members()
        .iter()
        .map(|(_, body)| format!("{body}\n"))
        .collect()
}

#[test]
fn a_header_with_no_space_after_its_last_offset_is_accepted() {
    let members = tree_members();
    let mut header = String::new();
    let mut offset = 0;
    for (number, body) in &members {
        header.push_str(&format!("{number} {offset} "));
        offset += body.len() + 1;
    }
    let header = header.trim_end().to_owned();
    let data = format!("{header}\n{}", tree_bodies());
    let dictionary = format!(
        "/Type /ObjStm /N {} /First {}",
        members.len(),
        header.len() + 1
    );
    converts_with(&framed_object_stream(
        OBJECT_STREAM,
        &dictionary,
        data.as_bytes(),
        false,
    ));
    let tight = framed_object_stream(
        OBJECT_STREAM,
        "/Type /ObjStm /N 1 /First 3",
        b"1 0\n<< >>",
        false,
    );
    converts_with(&tight);
}

#[test]
fn an_empty_object_stream_whose_header_fills_the_data_is_accepted() {
    converts_with(&framed_object_stream(
        OBJECT_STREAM,
        "/Type /ObjStm /N 0 /First 4",
        b"    ",
        false,
    ));
}

fn with_xref_dictionary(extra: &str, entries: &[u8]) -> Vec<u8> {
    let mut data = b"%PDF-1.5\n".to_vec();
    data.extend_from_slice(&content_stream_object(4, "Hello"));
    data.extend_from_slice(&object_stream(OBJECT_STREAM, &tree_members(), false));
    data.extend_from_slice(&stream_object_with(
        XREF_STREAM,
        &format!("/Type /XRef /Size 8 /Root 1 0 R {extra}"),
        entries,
    ));
    data.extend_from_slice(b"startxref\n0\n%%EOF\n");
    data
}

#[test]
fn a_cross_reference_field_of_the_widest_allowed_size_is_read() {
    let data = with_xref_dictionary("/W [0 8 0]", &[0; 64]);
    document_text(&data, &ProcessingLimits::default()).expect("eight-byte fields");
}

#[test]
fn a_cross_reference_stream_whose_fields_all_have_width_zero_is_refused() {
    let data = with_xref_dictionary("/W [0 0 0]", &[]);
    refused_with(&data, "missing or invalid /W");
}
