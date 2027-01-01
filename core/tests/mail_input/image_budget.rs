use super::support::*;
use crate::common::rich::base64 as encode;
use iqleb_core::rich_content::DocumentBlock;

const PNG_HEADER: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0";
const BUDGET: usize = 32 * 1024 * 1024;
const URI_PREFIX: usize = "data:image/png;base64,".len();

fn png_of(size: usize) -> String {
    let mut bytes = PNG_HEADER.to_vec();
    bytes.resize(size, 0);
    encode(&bytes)
}

fn uri_length(size: usize) -> usize {
    URI_PREFIX + size.div_ceil(3) * 4
}

fn embedded_images(small_size: usize) -> usize {
    let big = png_of(7_000_000);
    let small = png_of(small_size);
    let document = eml(message(
        "Content-Type: multipart/related; boundary=b\n",
        &format!(
            "--b\nContent-Type: text/html\n\n<img src=\"cid:big\"><img src=\"cid:big\"><img src=\"cid:big\"><img src=\"cid:small\">\n--b\nContent-Type: image/png\nContent-ID: <big>\nContent-Transfer-Encoding: base64\n\n{big}\n--b\nContent-Type: image/png\nContent-ID: <small>\nContent-Transfer-Encoding: base64\n\n{small}\n--b--\n"
        ),
    ));
    blocks(&document)
        .iter()
        .filter(|block| matches!(block, DocumentBlock::Image(_)))
        .count()
}

#[test]
fn references_filling_the_image_budget_exactly_are_all_embedded() {
    let small_size = 4_165_752;
    assert_eq!(3 * uri_length(7_000_000) + uri_length(small_size), BUDGET);
    assert_eq!(embedded_images(small_size), 4);
}

#[test]
fn a_reference_that_would_pass_the_image_budget_by_a_byte_is_not_embedded() {
    let small_size = 4_165_753;
    assert_eq!(
        3 * uri_length(7_000_000) + uri_length(small_size),
        BUDGET + 4
    );
    assert_eq!(embedded_images(small_size), 3);
}
