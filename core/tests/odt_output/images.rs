use super::support::*;
use iqleb_core::rich_content::{CanvasSize, DocumentBlock, Image, MediaId};

#[test]
fn a_png_round_trips_with_size_alt_text_and_description() {
    let image = Image {
        alt_text: Some("A dot & more".to_owned()),
        description: Some("Long <description>".to_owned()),
        size: Some(CanvasSize {
            width_emu: 1_234_567,
            height_emu: 765_431,
        }),
        ..png_image("m1")
    };
    let document = image_document("image/png", PNG, image);
    let report = written(&document);
    assert!(report.diagnostics.is_empty());
    let reopened = reopen(&report.bytes);
    let DocumentBlock::Image(read) = &blocks(&reopened)[0] else {
        panic!("an image block")
    };
    assert_eq!(read.alt_text.as_deref(), Some("A dot & more"));
    assert_eq!(read.description.as_deref(), Some("Long <description>"));
    assert_eq!(
        read.size,
        Some(CanvasSize {
            width_emu: 1_234_567,
            height_emu: 765_431
        })
    );
    assert_eq!(reopened.media[&read.media].bytes, PNG);
    assert_eq!(blocks(&reopened).len(), 1);
}

#[test]
fn an_image_without_a_size_gets_one_from_its_pixels() {
    let document = image_document("image/png", PNG, png_image("m1"));
    let reopened = roundtrip(&document);
    let DocumentBlock::Image(read) = &blocks(&reopened)[0] else {
        panic!("an image block")
    };
    let size = read.size.expect("a size");
    assert!(size.width_emu > 0 && size.height_emu > 0);
}

#[test]
fn an_image_used_twice_is_stored_once() {
    let mut document = image_document("image/png", PNG, png_image("m1"));
    document.sections[0]
        .blocks
        .push(DocumentBlock::Image(png_image("m1")));
    let report = written(&document);
    let mut package = Package::open(&report.bytes);
    let pictures: Vec<_> = package
        .names
        .iter()
        .filter(|name| name.starts_with("Pictures/"))
        .collect();
    assert_eq!(pictures.len(), 1);
    assert_eq!(
        package.method("Pictures/image1.png"),
        zip::CompressionMethod::Stored
    );
    assert_eq!(reopen(&report.bytes).media.len(), 1);
}

#[test]
fn unsupported_media_is_dropped_and_reported() {
    for (media_type, bytes) in [
        ("image/gif", &b"GIF89a\x01\x00\x01\x00\x00\x00\x00;"[..]),
        ("image/png", &b"not a png"[..]),
    ] {
        let document = image_document(media_type, bytes, png_image("m1"));
        let report = written(&document);
        assert_eq!(report.diagnostics.len(), 1, "{media_type}");
        assert_eq!(report.diagnostics[0].construct, "image format");
        let reopened = reopen(&report.bytes);
        assert!(blocks(&reopened).is_empty());
    }
}

#[test]
fn a_dangling_media_reference_is_rejected() {
    let mut document = image_document("image/png", PNG, png_image("m1"));
    document.media.clear();
    document.sections[0].blocks[0] = DocumentBlock::Image(Image {
        media: MediaId("absent".to_owned()),
        ..png_image("absent")
    });
    assert!(iqleb_core::rich_content::write_odt(&document, &|| false).is_err());
}

#[test]
fn a_picture_larger_than_the_text_area_is_scaled_to_fit_it() {
    const CENTIMETRE: i64 = 360_000;
    for (width, height, expected) in [
        (
            5 * CENTIMETRE,
            257 * CENTIMETRE,
            ["0.500000cm", "25.700000cm"],
        ),
        (
            170 * CENTIMETRE,
            5 * CENTIMETRE,
            ["17.000000cm", "0.500000cm"],
        ),
        (
            34 * CENTIMETRE,
            257 * CENTIMETRE,
            ["3.400000cm", "25.700000cm"],
        ),
        (
            170 * CENTIMETRE,
            26 * CENTIMETRE,
            ["17.000000cm", "2.600000cm"],
        ),
        (
            17 * CENTIMETRE,
            25 * CENTIMETRE,
            ["17.000000cm", "25.000000cm"],
        ),
        (1, 4_000_000_000_000_000_000, ["0.000003cm", "25.700000cm"]),
        (4_000_000_000_000_000_000, 1, ["17.000000cm", "0.000003cm"]),
    ] {
        let image = Image {
            size: Some(CanvasSize {
                width_emu: width,
                height_emu: height,
            }),
            ..png_image("m1")
        };
        let report = written(&image_document("image/png", PNG, image));
        let content = Package::open(&report.bytes).text("content.xml");
        let [width, height] = expected;
        assert!(
            content.contains(&format!("svg:width=\"{width}\" svg:height=\"{height}\"")),
            "{expected:?}"
        );
    }
}
