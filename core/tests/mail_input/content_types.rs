use super::support::*;

#[test]
fn a_comment_after_the_media_type_is_ignored() {
    let document = eml(message(
        "Content-Type: text/html(a comment)\n",
        "<p>hello html</p>\n",
    ));
    let text = all_text(&document);
    assert!(text.contains("hello html"), "{text}");
    assert!(!text.contains("Attachments"), "{text}");
}

#[test]
fn a_transfer_encoding_is_matched_without_regard_to_case() {
    let document = eml(message(
        "Content-Type: multipart/mixed; boundary=b\n",
        "--b\nContent-Type: application/octet-stream; name=a.bin\nContent-Disposition: attachment; filename=a.bin\nContent-Transfer-Encoding: BASE64\n\nQUJDREU=\n--b--\n",
    ));
    assert!(all_text(&document).contains("a.bin — application/octet-stream — 5 B"));
}
