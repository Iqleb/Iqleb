use iqleb_core::rich_content::{
    BitmapFill, BitmapMode, EmbeddedMedia, MediaId, ModelValidationError, Presentation, ShapeFill,
    MAX_BITMAP_PIXELS,
};

use super::support::*;

fn deck_with(fill: ShapeFill, media: Vec<(&str, Vec<u8>)>) -> Presentation {
    let mut presentation = one_slide(vec![object(
        Some(bounds(10.0, 10.0, 100.0, 100.0)),
        shape(
            iqleb_core::rich_content::ShapeGeometry::Preset(
                iqleb_core::rich_content::PresetGeometry::Rectangle,
            ),
            fill,
            None,
            None,
        ),
    )]);
    for (name, bytes) in media {
        presentation.media.insert(
            MediaId(name.to_owned()),
            EmbeddedMedia {
                media_type: "image/png".to_owned(),
                bytes,
            },
        );
    }
    presentation
}

fn stretched(name: &str) -> ShapeFill {
    ShapeFill::Bitmap(BitmapFill {
        media: MediaId(name.to_owned()),
        mode: BitmapMode::Stretch,
    })
}

fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut body = kind.to_vec();
    body.extend_from_slice(data);
    let mut bytes = (data.len() as u32).to_be_bytes().to_vec();
    bytes.extend_from_slice(&body);
    let mut crc = flate2::Crc::new();
    crc.update(&body);
    bytes.extend_from_slice(&crc.sum().to_be_bytes());
    bytes
}

fn blank_png(width: u32, height: u32) -> Vec<u8> {
    use std::io::Write;
    let mut header = width.to_be_bytes().to_vec();
    header.extend_from_slice(&height.to_be_bytes());
    header.extend_from_slice(&[1, 0, 0, 0, 0]);
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    let row = vec![0u8; 1 + width.div_ceil(8) as usize];
    for _ in 0..height {
        encoder.write_all(&row).expect("deflate");
    }
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.extend(chunk(b"IHDR", &header));
    bytes.extend(chunk(b"IDAT", &encoder.finish().expect("deflate")));
    bytes.extend(chunk(b"IEND", &[]));
    bytes
}

#[test]
fn a_decodable_picture_validates() {
    let presentation = deck_with(
        stretched("a.png"),
        vec![("a.png", png(2, 2, |_, _| [1, 2, 3, 255]))],
    );
    presentation.validate().expect("valid");
}

#[test]
fn a_missing_picture_is_dangling() {
    let presentation = deck_with(stretched("a.png"), Vec::new());
    assert_eq!(
        presentation.validate(),
        Err(ModelValidationError::DanglingMedia {
            id: MediaId("a.png".to_owned())
        })
    );
}

#[test]
fn bytes_that_are_not_a_picture_are_undecodable() {
    let presentation = deck_with(
        stretched("a.png"),
        vec![("a.png", b"not a picture".to_vec())],
    );
    assert_eq!(
        presentation.validate(),
        Err(ModelValidationError::UndecodableMedia {
            id: MediaId("a.png".to_owned())
        })
    );
}

#[test]
fn a_background_picture_is_checked_too() {
    let mut presentation = deck_with(ShapeFill::None, Vec::new());
    presentation.slides[0].background = Some(stretched("gone.png"));
    assert_eq!(
        presentation.validate(),
        Err(ModelValidationError::DanglingMedia {
            id: MediaId("gone.png".to_owned())
        })
    );
}

#[test]
fn the_picture_pixel_count_is_bounded_at_n_n_plus_one_and_eight_n() {
    let width = 10_000u32;
    let rows = (MAX_BITMAP_PIXELS / u64::from(width)) as u32;
    let outcome = |height: u32| {
        deck_with(
            stretched("a.png"),
            vec![("a.png", blank_png(width, height))],
        )
        .validate()
    };
    assert_eq!(outcome(rows), Ok(()));
    assert!(matches!(
        outcome(rows + 1),
        Err(ModelValidationError::UndecodableMedia { .. })
    ));
    assert!(matches!(
        outcome(rows * 8),
        Err(ModelValidationError::UndecodableMedia { .. })
    ));
}
