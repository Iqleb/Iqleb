use super::support::*;
use super::*;

fn update(data: &mut Vec<u8>, objects: &[u8], trailer: &str) {
    let at = data.len();
    data.extend_from_slice(objects);
    data.extend_from_slice(
        format!("xref\n0 1\n0000000000 65535 f \ntrailer\n<< /Size 20 /Root 1 0 R {trailer} >>\nstartxref\n{at}\n%%EOF\n").as_bytes(),
    );
}

fn page_pointing_at(content: u32) -> (u32, String) {
    (
        3,
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents {content} 0 R >>"),
    )
}

#[test]
fn a_later_top_level_definition_replaces_the_object_stream_member() {
    let mut data = compressed_pdf("Draft text", true);
    let mut objects = content_stream_object(8, "Final text");
    let (number, body) = page_pointing_at(8);
    objects.extend_from_slice(format!("{number} 0 obj\n{body}\nendobj\n").as_bytes());
    update(&mut data, &objects, "/Prev 0");
    let text = document_text(&data, &ProcessingLimits::default()).expect("update converts");
    assert!(text.contains("Final text") && !text.contains("Draft text"));
}

#[test]
fn a_later_object_stream_member_replaces_the_earlier_top_level_object() {
    let mut data = plain_pdf("Draft text");
    let mut objects = content_stream_object(8, "Final text");
    objects.extend_from_slice(&object_stream(9, &[page_pointing_at(8)], true));
    update(&mut data, &objects, "/Prev 0");
    let text = document_text(&data, &ProcessingLimits::default()).expect("update converts");
    assert!(text.contains("Final text") && !text.contains("Draft text"));
}

#[test]
fn a_later_object_stream_replaces_a_member_of_an_earlier_one() {
    let mut data = compressed_pdf("Draft text", true);
    let mut objects = content_stream_object(8, "Final text");
    objects.extend_from_slice(&object_stream(9, &[page_pointing_at(8)], false));
    update(&mut data, &objects, "/Prev 0");
    let text = document_text(&data, &ProcessingLimits::default()).expect("update converts");
    assert!(text.contains("Final text") && !text.contains("Draft text"));
}

#[test]
fn an_earlier_object_stream_does_not_replace_a_later_top_level_object() {
    let mut data = b"%PDF-1.5\n".to_vec();
    data.extend_from_slice(&content_stream_object(8, "Draft text"));
    data.extend_from_slice(&object_stream(9, &[page_pointing_at(8)], false));
    let mut plain = plain_pdf("Final text");
    data.extend_from_slice(&plain.split_off(b"%PDF-1.4\n".len()));
    let text = document_text(&data, &ProcessingLimits::default()).expect("converts");
    assert!(text.contains("Final text") && !text.contains("Draft text"));
}

#[test]
fn an_earlier_revisions_cross_reference_stream_is_not_refused_when_its_object_stream_was_rewritten()
{
    let tree = tree_members();
    let reordered: Vec<(u32, String)> = tree.iter().rev().cloned().collect();
    let mut data = b"%PDF-1.5\n".to_vec();
    data.extend_from_slice(&content_stream_object(4, "Draft text"));
    data.extend_from_slice(&object_stream(OBJECT_STREAM, &tree, false));
    data.extend_from_slice(&xref_stream(
        XREF_STREAM,
        &xref_entries(&tree_compressed()),
        false,
        "",
    ));
    data.extend_from_slice(&content_stream_object(8, "Final text"));
    let mut rewritten = reordered.clone();
    rewritten[1] = page_pointing_at(8);
    data.extend_from_slice(&object_stream(OBJECT_STREAM, &rewritten, false));
    let entries = xref_entries(&[
        (5, OBJECT_STREAM, 0),
        (3, OBJECT_STREAM, 1),
        (2, OBJECT_STREAM, 2),
        (1, OBJECT_STREAM, 3),
    ]);
    data.extend_from_slice(&xref_stream(10, &entries, false, "/Prev 0"));
    data.extend_from_slice(b"startxref\n0\n%%EOF\n");
    let text = document_text(&data, &ProcessingLimits::default()).expect("update converts");
    assert!(text.contains("Final text") && !text.contains("Draft text"));
}

#[test]
fn objects_from_a_superseded_object_stream_still_count_against_the_object_budget() {
    let mut data = compressed_pdf("Draft text", true);
    update(
        &mut data,
        &object_stream(9, &[page_pointing_at(4)], false),
        "/Prev 0",
    );
    let mut limits = ProcessingLimits::default();
    limits.pdf.max_objects = 8;
    assert_eq!(
        document_text(&data, &limits).unwrap_err().code(),
        SafetyCode::LimitExceeded
    );
}
