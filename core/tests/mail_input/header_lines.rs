use super::support::*;

#[test]
fn the_cc_field_is_listed_in_the_header_block() {
    let document = eml("From: a@example.com\nCc: c@example.com\nSubject: s\n\nbody\n");
    assert!(all_text(&document).contains("Cc: c@example.com"));
}

#[test]
fn a_header_field_with_a_blank_value_is_not_listed() {
    let document = eml("From: a@example.com\nTo:\nCc: c@example.com\nSubject: s\n\nbody\n");
    let text = all_text(&document);
    assert!(text.contains("Cc: c@example.com"), "{text}");
    assert!(!text.contains("To:"), "{text}");
}

#[test]
fn malformed_header_lines_inside_a_mime_part_are_counted() {
    let document = eml(message(
        "Content-Type: multipart/mixed; boundary=b\n",
        "--b\nContent-Type: text/plain\nnot a field\n\nbody\n--b--\n",
    ));
    assert!(reasons(&document).contains(&"mail-header-malformed".to_owned()));
}
