use super::support::{convert, pdf, source, Page, LETTER};

fn replace_nth(bytes: &[u8], from: &[u8], to: &[u8], nth: usize) -> Vec<u8> {
    let position = bytes
        .windows(from.len())
        .enumerate()
        .filter(|(_, window)| *window == from)
        .map(|(index, _)| index)
        .nth(nth)
        .expect("occurrence");
    let mut result = bytes[..position].to_vec();
    result.extend_from_slice(to);
    result.extend_from_slice(&bytes[position + from.len()..]);
    result
}

const LINE: &str = "BT /F1 12 Tf 72 720 Td (Text) Tj ET";

#[test]
fn pages_of_different_sizes_are_refused_because_a_deck_has_one_slide_size() {
    let directory = tempfile::tempdir().unwrap();
    let bytes = pdf(LETTER, &[Page::Content(LINE), Page::Content(LINE)]);
    let bytes = replace_nth(&bytes, b"[0 0 612 792]", b"[0 0 400 300]", 1);
    let input = source(directory.path(), "mixed.pdf", &bytes);
    let output = directory.path().join("mixed.pptx");
    let error = convert(&input, &output).unwrap_err();
    assert_eq!(error.kind(), "document-refused");
    assert!(
        error.to_string().contains("(unsupported-content"),
        "{error}"
    );
    assert!(error.to_string().contains("one slide size"), "{error}");
    assert!(!output.exists());
}

#[test]
fn a_rotated_page_is_refused_and_nothing_is_rotated() {
    let directory = tempfile::tempdir().unwrap();
    let bytes = pdf(LETTER, &[Page::Content(LINE)]);
    let bytes = replace_nth(
        &bytes,
        b"/Type /Page /Parent",
        b"/Type /Page /Rotate 90 /Parent",
        0,
    );
    let input = source(directory.path(), "rotated.pdf", &bytes);
    let output = directory.path().join("rotated.pptx");
    let error = convert(&input, &output).unwrap_err();
    assert_eq!(error.kind(), "document-refused");
    assert!(
        error.to_string().contains("(unsupported-content"),
        "{error}"
    );
    assert!(!output.exists());
}

#[test]
fn a_page_outside_the_powerpoint_slide_range_is_refused() {
    let directory = tempfile::tempdir().unwrap();
    let bytes = pdf(
        "0 0 30 30",
        &[Page::Content("BT /F1 4 Tf 1 20 Td (x) Tj ET")],
    );
    let input = source(directory.path(), "tiny.pdf", &bytes);
    let output = directory.path().join("tiny.pptx");
    let error = convert(&input, &output).unwrap_err();
    assert_eq!(error.kind(), "document-refused");
    assert!(error.to_string().contains("(limit-exceeded"), "{error}");
    assert!(!output.exists());
}
