use super::support::*;
use iqleb_core::rich_content::DocumentBlock;

fn images_in(html: &str) -> (usize, String) {
    let document = eml(message(
        "Content-Type: multipart/related; boundary=b\n",
        &format!(
            "--b\nContent-Type: text/html\n\n{html}\n--b\nContent-Type: image/png\nContent-ID: <big>\nContent-Transfer-Encoding: base64\n\n{PNG}\n--b--\n"
        ),
    ));
    let images = blocks(&document)
        .iter()
        .filter(|block| matches!(block, DocumentBlock::Image(_)))
        .count();
    (images, all_text(&document))
}

#[test]
fn a_content_id_reference_in_single_quotes_is_embedded() {
    assert_eq!(images_in("<img src='cid:big'>").0, 1);
}

#[test]
fn a_cid_prefix_at_the_very_start_of_the_html_is_plain_text() {
    let (images, text) = images_in("cid:big is mentioned");
    assert_eq!(images, 0);
    assert!(text.contains("cid:big is mentioned"), "{text}");
}
