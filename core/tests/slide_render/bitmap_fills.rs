use iqleb_core::rich_content::{BitmapFill, BitmapMode, Presentation, ShapeFill, ShapeGeometry};
use iqleb_core::slide_render::Op;

use super::support::*;

fn fill_of(presentation: &mut Presentation, bytes: Vec<u8>) -> ShapeFill {
    let image = picture(presentation, "Pictures/fill.png", bytes, "image/png");
    ShapeFill::Bitmap(BitmapFill {
        media: image.media,
        mode: BitmapMode::Stretch,
    })
}

fn shaped(geometry: ShapeGeometry, bytes: Vec<u8>) -> Presentation {
    let mut presentation = deck(vec![vec![]]);
    let fill = fill_of(&mut presentation, bytes);
    presentation.slides[0].elements.push(object(
        Some(bounds(100.0, 100.0, 200.0, 200.0)),
        shape(geometry, fill, None, None),
    ));
    presentation
}

fn rectangle() -> ShapeGeometry {
    ShapeGeometry::Preset(iqleb_core::rich_content::PresetGeometry::Rectangle)
}

#[test]
fn a_stretched_bitmap_covers_the_shape_box() {
    let presentation = shaped(rectangle(), two_tone());
    assert_eq!(pixel(&presentation, 120, 200), RED);
    assert_eq!(pixel(&presentation, 280, 200), BLUE);
    assert_eq!(pixel(&presentation, 20, 200), WHITE);
    assert_eq!(pixel(&presentation, 320, 200), WHITE);
}

#[test]
fn a_path_outline_clips_the_bitmap_in_the_raster_back_end() {
    let presentation = shaped(triangle(), two_tone());
    assert_eq!(pixel(&presentation, 120, 120), RED);
    assert_eq!(pixel(&presentation, 260, 120), BLUE);
    assert_eq!(pixel(&presentation, 280, 280), WHITE);
}

#[test]
fn the_picture_op_carries_the_outline_instead_of_a_rectangular_clip() {
    let presentation = shaped(triangle(), two_tone());
    let scene = scene(&presentation);
    let Some(Op::Image(image)) = scene.pages[0]
        .ops
        .iter()
        .find(|op| matches!(op, Op::Image(_)))
    else {
        panic!("expected an image op")
    };
    assert!(image.clip.is_none());
    assert_eq!(image.outline.as_ref().map(Vec::len), Some(4));
    assert_eq!(image.matrix.a, 200.0);
    assert_eq!(image.matrix.d, 200.0);
}

#[test]
fn the_pdf_back_end_clips_the_picture_to_the_outline() {
    let presentation = shaped(triangle(), two_tone());
    let content = content_streams(&pdf_bytes(&scene(&presentation)));
    assert!(
        content.contains("q\n100 305 m\n300 305 l\n100 105 l\nh\nW n\n"),
        "{content}"
    );
    assert!(content.contains("/Im0 Do\nQ"), "{content}");
}

#[test]
fn a_bitmap_background_fills_the_slide() {
    let mut presentation = deck(vec![vec![]]);
    presentation.slides[0].background = Some(fill_of(&mut presentation, two_tone()));
    assert_eq!(pixel(&presentation, 10, 10), RED);
    assert_eq!(pixel(&presentation, 700, 390), BLUE);
}

#[test]
fn a_picture_that_cannot_be_decoded_is_reported_and_not_drawn() {
    let mut bytes = two_tone();
    bytes.truncate(bytes.len() - 20);
    let presentation = shaped(rectangle(), bytes);
    let scene = scene(&presentation);
    assert!(!counts(&scene.pages[0].ops).contains_key("image"));
    assert!(scene
        .report
        .downgrades
        .contains_key("bitmap fill (undecodable picture)"));
    assert_eq!(pixel(&presentation, 200, 200), WHITE);
}

#[test]
fn the_same_picture_is_decoded_once_for_many_shapes() {
    let mut presentation = deck(vec![vec![]]);
    let fill = fill_of(&mut presentation, two_tone());
    for index in 0..3 {
        presentation.slides[0].elements.push(object(
            Some(bounds(10.0 + 100.0 * index as f32, 10.0, 80.0, 80.0)),
            shape(rectangle(), fill.clone(), None, None),
        ));
    }
    let bytes = pdf_bytes(&scene(&presentation));
    let text = String::from_utf8_lossy(&bytes);
    assert_eq!(text.matches("/Subtype /Image").count(), 1);
}
