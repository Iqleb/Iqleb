use iqleb_core::rich_content::{
    BitmapFill, BitmapMode, BitmapTile, Presentation, PresetGeometry, ShapeFill, ShapeGeometry,
};
use iqleb_core::slide_render::Op;

use super::support::*;

fn tile(width_pt: f32, height_pt: f32, offset_x_pt: f32, offset_y_pt: f32) -> BitmapMode {
    BitmapMode::Tile(BitmapTile {
        width_emu: emu(width_pt),
        height_emu: emu(height_pt),
        offset_x_emu: emu(offset_x_pt),
        offset_y_emu: emu(offset_y_pt),
    })
}

fn tiled(geometry: ShapeGeometry, mode: BitmapMode) -> Presentation {
    let mut presentation = deck(vec![vec![]]);
    let image = picture(
        &mut presentation,
        "Pictures/fill.png",
        two_tone(),
        "image/png",
    );
    presentation.slides[0].elements.push(object(
        Some(bounds(100.0, 100.0, 200.0, 200.0)),
        shape(
            geometry,
            ShapeFill::Bitmap(BitmapFill {
                media: image.media,
                mode,
            }),
            None,
            None,
        ),
    ));
    presentation
}

fn rectangle() -> ShapeGeometry {
    ShapeGeometry::Preset(PresetGeometry::Rectangle)
}

fn pdf_text(presentation: &Presentation) -> String {
    let bytes = pdf_bytes(&scene(presentation));
    String::from_utf8_lossy(&bytes).into_owned() + &content_streams(&bytes)
}

#[test]
fn the_picture_repeats_across_the_shape_box() {
    let presentation = tiled(rectangle(), tile(20.0, 10.0, 0.0, 0.0));
    assert_eq!(pixel(&presentation, 105, 105), RED);
    assert_eq!(pixel(&presentation, 115, 105), BLUE);
    assert_eq!(pixel(&presentation, 125, 105), RED);
    assert_eq!(pixel(&presentation, 135, 105), BLUE);
    assert_eq!(pixel(&presentation, 105, 125), RED);
    assert_eq!(pixel(&presentation, 95, 105), WHITE);
    assert_eq!(pixel(&presentation, 305, 105), WHITE);
}

#[test]
fn the_offset_moves_the_tile_grid_and_wraps_into_the_box() {
    let presentation = tiled(rectangle(), tile(20.0, 10.0, 5.0, 0.0));
    assert_eq!(pixel(&presentation, 102, 105), BLUE);
    assert_eq!(pixel(&presentation, 108, 105), RED);
    assert_eq!(pixel(&presentation, 118, 105), BLUE);
    let negative = tiled(rectangle(), tile(20.0, 10.0, -5.0, 0.0));
    assert_eq!(pixel(&negative, 102, 105), RED);
    assert_eq!(pixel(&negative, 108, 105), BLUE);
}

#[test]
fn a_path_outline_clips_the_tiles() {
    let presentation = tiled(triangle(), tile(20.0, 10.0, 0.0, 0.0));
    assert_eq!(pixel(&presentation, 105, 105), RED);
    assert_eq!(pixel(&presentation, 115, 105), BLUE);
    assert_eq!(pixel(&presentation, 280, 280), WHITE);
}

#[test]
fn the_scene_holds_one_tiled_op_however_many_tiles_fit() {
    let presentation = tiled(rectangle(), tile(1.0, 1.0, 0.0, 0.0));
    let scene = scene(&presentation);
    let counts = counts(&scene.pages[0].ops);
    assert_eq!(counts.get("tiled"), Some(&1));
    assert!(matches!(
        scene.pages[0].ops.last(),
        Some(Op::Tiled(op)) if op.matrix.a == 1.0 && op.matrix.d == 1.0 && op.matrix.e == 100.0
    ));
}

#[test]
fn the_pdf_back_end_fills_the_outline_with_a_tiling_pattern() {
    let presentation = tiled(triangle(), tile(20.0, 10.0, 0.0, 0.0));
    let text = pdf_text(&presentation);
    assert!(text.contains("/PatternType 1"), "{text}");
    assert!(text.contains("/XStep 1 /YStep 1"), "{text}");
    assert!(text.contains("/Matrix [20 0 0 10 100 295]"), "{text}");
    assert!(text.contains("/Pattern << /P0 "), "{text}");
    assert!(
        text.contains("q\n/Pattern cs\n/P0 scn\n100 305 m\n300 305 l\n100 105 l\nh\nf\nQ\n"),
        "{text}"
    );
}

#[test]
fn tiles_of_one_picture_share_one_image_object() {
    let mut presentation = tiled(rectangle(), tile(20.0, 10.0, 0.0, 0.0));
    let fill = match &presentation.slides[0].elements[0] {
        iqleb_core::rich_content::SlideElement::Object(object) => match &object.content {
            iqleb_core::rich_content::ObjectContent::Shape(shape) => shape.fill.clone(),
            other => panic!("not a shape: {other:?}"),
        },
        other => panic!("not an object: {other:?}"),
    };
    presentation.slides[0].elements.push(object(
        Some(bounds(10.0, 10.0, 50.0, 50.0)),
        shape(rectangle(), fill, None, None),
    ));
    let text = pdf_text(&presentation);
    assert_eq!(text.matches("/Subtype /Image").count(), 1);
    assert_eq!(text.matches("/PatternType 1").count(), 2);
}

#[test]
fn a_tiled_picture_that_cannot_be_decoded_is_reported_and_not_drawn() {
    let mut presentation = tiled(rectangle(), tile(20.0, 10.0, 0.0, 0.0));
    let media = presentation.media.values_mut().next().expect("media");
    media.bytes.truncate(media.bytes.len() - 20);
    let scene = scene(&presentation);
    assert!(!counts(&scene.pages[0].ops).contains_key("tiled"));
    assert!(scene
        .report
        .downgrades
        .contains_key("bitmap fill (undecodable picture)"));
}
