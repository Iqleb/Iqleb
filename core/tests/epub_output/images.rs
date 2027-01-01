use super::support::*;
use iqleb_core::rich_content::{write_epub, MAX_EPUB_IMAGE_BYTES};

#[test]
fn images_are_embedded_with_their_media_types() {
    let (document, media) = with_media(document_of(Vec::new()), "m1", "image/png", PNG.to_vec());
    let (mut document, jpeg) = with_media(document, "m2", "image/jpeg", JPEG.to_vec());
    document.sections[0].blocks = vec![
        image_block(&media, "first"),
        image_block(&jpeg, "second"),
        image_block(&media, "again"),
    ];
    let mut package = build(&document);
    assert_eq!(package.read("OEBPS/images/image-0001.png"), PNG);
    assert_eq!(
        package.read("OEBPS/images/image-0002.jpg"),
        [0xff, 0xd8, 0xff]
    );
    let opf = package.text("OEBPS/content.opf");
    assert!(
        opf.contains("href=\"images/image-0001.png\" media-type=\"image/png\""),
        "{opf}"
    );
    assert!(opf.contains("href=\"images/image-0002.jpg\" media-type=\"image/jpeg\""));
    let chapter = package.text("OEBPS/chapter-0001.xhtml");
    assert_eq!(chapter.matches("src=\"images/image-0001.png\"").count(), 2);
    assert!(chapter.contains("alt=\"second\"/>"));
    assert_well_formed_xml("chapter", &chapter);
    assert_eq!(
        package
            .names
            .iter()
            .filter(|name| name.contains("/images/"))
            .count(),
        2,
        "a repeated image is stored once"
    );
}

#[test]
fn images_that_epub_cannot_carry_are_noted_not_embedded() {
    let (mut document, bmp) =
        with_media(document_of(Vec::new()), "m", "image/bmp", vec![b'B', b'M']);
    document.sections[0].blocks = vec![image_block(&bmp, "scan")];
    let report = write_epub(&document, "t", &|| false).unwrap();
    let mut package = Package::open(report.bytes);
    assert!(!package.names.iter().any(|name| name.contains("/images/")));
    assert!(package
        .text("OEBPS/chapter-0001.xhtml")
        .contains("[image omitted: scan]"));
    let omitted = report
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.construct == "image")
        .expect("an image diagnostic");
    assert_eq!(
        omitted.reason.as_ref().unwrap().id,
        "epub-write-image-omitted"
    );
    assert!(omitted.message.contains("PNG, JPEG, GIF and WebP"));
}

#[test]
fn an_oversized_image_is_omitted() {
    let (mut document, media) = with_media(
        document_of(Vec::new()),
        "big",
        "image/png",
        signed(PNG, MAX_EPUB_IMAGE_BYTES + 1),
    );
    document.sections[0].blocks = vec![image_block(&media, "huge")];
    let package = build(&document);
    assert!(!package.names.iter().any(|name| name.contains("/images/")));
}

#[test]
fn a_zero_byte_image_is_omitted_with_a_note() {
    let (mut document, media) = with_media(document_of(Vec::new()), "m", "image/png", Vec::new());
    document.sections[0].blocks = vec![image_block(&media, "blank")];
    let report = write_epub(&document, "t", &|| false).unwrap();
    let mut package = Package::open(report.bytes);
    assert!(!package.names.iter().any(|name| name.contains("/images/")));
    assert!(!package.text("OEBPS/content.opf").contains("image/png"));
    assert!(package
        .text("OEBPS/chapter-0001.xhtml")
        .contains("[image omitted: blank]"));
    let empty = report
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.construct == "empty image")
        .expect("an empty image diagnostic");
    assert_eq!(empty.reason.as_ref().unwrap().id, "epub-write-image-empty");
    assert!(empty.message.contains("no bytes"), "{}", empty.message);
}
