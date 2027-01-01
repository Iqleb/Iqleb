use super::support::*;

fn listed(body: &str) -> String {
    let document = eml(message(
        "Content-Type: multipart/mixed; boundary=b\n",
        &format!(
            "--b\nContent-Type: application/octet-stream; name=a.bin\nContent-Disposition: attachment; filename=a.bin\nContent-Transfer-Encoding: base64\n\n{body}\n--b--\n"
        ),
    ));
    all_text(&document)
}

#[test]
fn a_padded_base64_attachment_reports_its_decoded_size() {
    assert!(listed("QQ==").contains("a.bin — application/octet-stream — 1 B"));
    assert!(listed("QUJDREU=").contains("a.bin — application/octet-stream — 5 B"));
}

#[test]
fn an_inline_image_over_the_embedding_limit_is_not_embedded() {
    let eight_mib_and_one = 8 * 1024 * 1024 + 1;
    let encoded = "AAAA".repeat(eight_mib_and_one / 3);
    let document = eml(message(
        "Content-Type: multipart/related; boundary=b\n",
        &format!(
            "--b\nContent-Type: text/html\n\n<img src=\"cid:big\">\n--b\nContent-Type: image/png\nContent-ID: <big>\nContent-Transfer-Encoding: base64\n\n{encoded}\n--b--\n"
        ),
    ));
    assert!(document.media.is_empty());
    assert!(all_text(&document).contains("Inline images: 1"));
}

#[test]
fn separately_padded_base64_chunks_report_their_decoded_size() {
    assert!(listed("QQ==\nQQ==\nQUJDREU=").contains("a.bin — application/octet-stream — 7 B"));
}
