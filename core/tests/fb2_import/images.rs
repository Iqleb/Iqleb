use super::support::*;
use iqleb_core::rich_content::{read_fb2, DocumentBlock};

fn png_binary(id: &str) -> String {
    format!(
        "<binary id=\"{id}\" content-type=\"image/png\">{}</binary>",
        base64(PNG)
    )
}

#[test]
fn the_cover_and_body_images_are_kept_in_order() {
    let document = read_fb2(&fixture("gutenberg-alice.fb2"))
        .expect("read fixture")
        .document;
    assert!(matches!(
        blocks(&document).first(),
        Some(DocumentBlock::Image(_))
    ));
    assert_eq!(images(&document), 2);
    assert_eq!(document.media.len(), 2);
    assert!(document
        .media
        .values()
        .all(|media| media.media_type == "image/png" && media.bytes == PNG));
    assert!(diagnostic_constructs(&document).contains(&"image format"));
}

#[test]
fn an_image_used_twice_is_stored_once() {
    let document = read_book(&book(
        "",
        "<body><section><image l:href=\"#a\"/><p>x</p><image l:href=\"#a\"/></section></body>",
        &png_binary("a"),
    ));
    assert_eq!(images(&document), 2);
    assert_eq!(document.media.len(), 1);
}

#[test]
fn missing_remote_and_cell_images_are_reported_not_fetched() {
    let document = read_book(&book(
        "",
        "<body><section><image l:href=\"#nope\"/><image l:href=\"https://example.com/a.png\"/><table><tr><td><image l:href=\"#a\"/>cell</td></tr></table><p>x</p></section></body>",
        &png_binary("a"),
    ));
    assert_eq!(images(&document), 0);
    let constructs = diagnostic_constructs(&document);
    for expected in ["missing image", "remote image", "image in table cell"] {
        assert!(constructs.contains(&expected), "{constructs:?}");
    }
}

#[test]
fn undecodable_base64_is_reported_as_an_unsupported_image() {
    let document = read_book(&book(
        "",
        "<body><section><image l:href=\"#bad\"/><p>x</p></section></body>",
        "<binary id=\"bad\" content-type=\"image/png\">!!notbase64!!</binary>",
    ));
    assert_eq!(images(&document), 0);
    assert!(diagnostic_constructs(&document).contains(&"image format"));
}

#[test]
fn inline_images_split_the_paragraph() {
    let document = read_book(&book(
        "",
        "<body><section><p>before <image l:href=\"#a\"/> after</p></section></body>",
        &png_binary("a"),
    ));
    assert_eq!(paragraph_texts(&document), ["before", "after"]);
    assert!(matches!(blocks(&document)[1], DocumentBlock::Image(_)));
}
