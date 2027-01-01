use iqleb_core::rich_content::{
    BitmapFill, BitmapMode, BitmapTile, EmbeddedMedia, MediaId, ModelValidationError, Presentation,
    PresetGeometry, ShapeFill, ShapeGeometry, MAX_TILE_EXTENT_EMU, MIN_TILE_EXTENT_EMU,
};

use super::support::*;

fn deck_with(tile: BitmapTile) -> Presentation {
    let mut presentation = one_slide(vec![object(
        Some(bounds(10.0, 10.0, 100.0, 100.0)),
        shape(
            ShapeGeometry::Preset(PresetGeometry::Rectangle),
            ShapeFill::Bitmap(BitmapFill {
                media: MediaId("a.png".to_owned()),
                mode: BitmapMode::Tile(tile),
            }),
            None,
            None,
        ),
    )]);
    presentation.media.insert(
        MediaId("a.png".to_owned()),
        EmbeddedMedia {
            media_type: "image/png".to_owned(),
            bytes: png(2, 2, |_, _| [1, 2, 3, 255]),
        },
    );
    presentation
}

fn tile(width: i64, height: i64, x: i64, y: i64) -> BitmapTile {
    BitmapTile {
        width_emu: width,
        height_emu: height,
        offset_x_emu: x,
        offset_y_emu: y,
    }
}

fn accepted(tile: BitmapTile) -> bool {
    match deck_with(tile).validate() {
        Ok(()) => true,
        Err(ModelValidationError::BitmapOutOfRange { slide: 0 }) => false,
        Err(other) => panic!("unexpected {other:?}"),
    }
}

#[test]
fn the_tile_extent_is_bounded_at_n_n_plus_one_and_eight_n() {
    let middle = MIN_TILE_EXTENT_EMU;
    for (value, expected) in [
        (MAX_TILE_EXTENT_EMU, true),
        (MAX_TILE_EXTENT_EMU + 1, false),
        (MAX_TILE_EXTENT_EMU * 8, false),
        (MIN_TILE_EXTENT_EMU, true),
        (MIN_TILE_EXTENT_EMU - 1, false),
        (0, false),
        (-middle, false),
        (i64::MAX, false),
        (i64::MIN, false),
    ] {
        assert_eq!(accepted(tile(value, middle, 0, 0)), expected, "{value}");
        assert_eq!(accepted(tile(middle, value, 0, 0)), expected, "{value}");
    }
}

#[test]
fn the_tile_offset_is_bounded_at_n_n_plus_one_and_eight_n() {
    let size = MIN_TILE_EXTENT_EMU;
    for (value, expected) in [
        (MAX_TILE_EXTENT_EMU, true),
        (-MAX_TILE_EXTENT_EMU, true),
        (MAX_TILE_EXTENT_EMU + 1, false),
        (-MAX_TILE_EXTENT_EMU - 1, false),
        (MAX_TILE_EXTENT_EMU * 8, false),
        (-MAX_TILE_EXTENT_EMU * 8, false),
        (0, true),
        (i64::MAX, false),
        (i64::MIN, false),
    ] {
        assert_eq!(accepted(tile(size, size, value, 0)), expected, "{value}");
        assert_eq!(accepted(tile(size, size, 0, value)), expected, "{value}");
    }
}

#[test]
fn an_out_of_range_tile_is_refused_by_the_renderer_before_drawing() {
    let presentation = deck_with(tile(0, 0, 0, 0));
    let outcome = iqleb_core::slide_render::layout(
        &presentation,
        &iqleb_core::slide_render::RenderLimits::default(),
        &iqleb_core::ConversionCancellation::new(),
    );
    assert!(matches!(
        outcome,
        Err(iqleb_core::slide_render::RenderError::Invalid(_))
    ));
}
