use super::*;

fn append_update(data: &mut Vec<u8>, text: &str) {
    data.extend_from_slice(&content_object(text));
    data.extend_from_slice(b"xref\n0 1\n0000000000 65535 f \ntrailer\n<< /Size 6 /Root 1 0 R /Prev 0 >>\nstartxref\n0\n%%EOF\n");
}

#[test]
fn incremental_update_replaces_the_earlier_object() {
    let mut data = base_pdf("Draft text");
    append_update(&mut data, "Final text");
    let text = document_text(&data, &ProcessingLimits::default()).expect("incremental update");
    assert!(text.contains("Final text"));
    assert!(!text.contains("Draft text"));
}

#[test]
fn the_last_of_several_definitions_wins() {
    let mut data = base_pdf("Draft text");
    append_update(&mut data, "Middle text");
    append_update(&mut data, "Final text");
    let text = document_text(&data, &ProcessingLimits::default()).expect("two updates");
    assert!(text.contains("Final text"));
    assert!(!text.contains("Draft text") && !text.contains("Middle text"));
}

#[test]
fn repeated_objects_still_consume_the_object_budget() {
    let mut data = base_pdf("Draft text");
    append_update(&mut data, "Final text");
    let mut limits = ProcessingLimits::default();
    limits.pdf.max_objects = 5;
    let error = document_text(&data, &limits).unwrap_err();
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
}
