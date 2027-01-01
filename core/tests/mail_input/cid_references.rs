use super::support::*;
use crate::common::rich::images;

fn related(parts: &str) -> Vec<u8> {
    message(
        "MIME-Version: 1.0\nContent-Type: multipart/related; boundary=\"b\"\n",
        &format!("{parts}--b--\n"),
    )
}

fn html_part(html: &str) -> String {
    format!("--b\nContent-Type: text/html\n\n{html}\n")
}

fn png_part(headers: &str, body: &str) -> String {
    format!("--b\nContent-Type: image/png\n{headers}\n{body}\n")
}

#[test]
fn an_unquoted_cid_reference_is_embedded() {
    let document = eml(related(&format!(
        "{}{}",
        html_part("<p>a</p><img src=cid:one>"),
        png_part(
            "Content-ID: <one>\nContent-Transfer-Encoding: base64\n",
            PNG
        )
    )));
    assert_eq!(images(&document), 1);
}

#[test]
fn a_content_id_of_the_longest_allowed_length_is_embedded() {
    let cid = "c".repeat(256);
    let document = eml(related(&format!(
        "{}{}",
        html_part(&format!("<p>a</p><img src=\"cid:{cid}\">")),
        png_part(
            &format!("Content-ID: <{cid}>\nContent-Transfer-Encoding: base64\n"),
            PNG
        )
    )));
    assert_eq!(images(&document), 1);
}

#[test]
fn a_content_id_over_the_longest_allowed_length_is_not_embedded() {
    let cid = "c".repeat(257);
    let document = eml(related(&format!(
        "{}{}",
        html_part(&format!("<p>a</p><img src=\"cid:{cid}\">")),
        png_part(
            &format!("Content-ID: <{cid}>\nContent-Transfer-Encoding: base64\n"),
            PNG
        )
    )));
    assert_eq!(images(&document), 0);
}

#[test]
fn a_content_id_is_matched_without_regard_to_case() {
    let document = eml(related(&format!(
        "{}{}",
        html_part("<p>a</p><img src=\"cid:one\">"),
        png_part(
            "Content-ID: <ONE>\nContent-Transfer-Encoding: base64\n",
            PNG
        )
    )));
    assert_eq!(images(&document), 1);
}

#[test]
fn media_ids_stay_unique_across_the_html_parts_of_one_message() {
    let document = eml(related(&format!(
        "{}{}{}",
        html_part("<p>first</p><img src=\"cid:one\">"),
        html_part("<p>second</p><img src=\"cid:one\">"),
        png_part(
            "Content-ID: <one>\nContent-Transfer-Encoding: base64\n",
            PNG
        )
    )));
    assert_eq!(images(&document), 2);
    assert_eq!(document.media.len(), 2);
}

#[test]
fn an_image_that_is_not_base64_encoded_is_counted_not_embedded() {
    let document = eml(related(&format!(
        "{}{}",
        html_part("<p>a</p><img src=\"cid:one\">"),
        png_part("Content-ID: <one>\nContent-Transfer-Encoding: 7bit\n", PNG)
    )));
    assert_eq!(images(&document), 0);
    assert!(all_text(&document).contains("Inline images: 1"));
}

#[test]
fn an_image_attachment_with_a_content_id_is_listed_not_counted_inline() {
    let document = eml(related(&format!(
        "{}{}",
        html_part("<p>a</p>"),
        png_part(
            "Content-ID: <one>\nContent-Disposition: attachment; filename=\"pic.png\"\nContent-Transfer-Encoding: base64\n",
            PNG
        )
    )));
    let text = all_text(&document);
    assert!(text.contains("pic.png — image/png"), "{text}");
    assert!(!text.contains("Inline images"), "{text}");
}

#[test]
fn an_image_with_an_inline_disposition_and_no_content_id_is_counted_inline() {
    let document = eml(related(&format!(
        "{}{}",
        html_part("<p>a</p>"),
        png_part(
            "Content-Disposition: inline\nContent-Transfer-Encoding: base64\n",
            PNG
        )
    )));
    let text = all_text(&document);
    assert!(text.contains("Inline images: 1"), "{text}");
    assert!(!text.contains("Attachments"), "{text}");
}
