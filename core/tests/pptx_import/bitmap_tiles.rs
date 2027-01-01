use std::io::Cursor;

use iqleb_core::rich_content::{
    BitmapFill, BitmapMode, BitmapTile, Presentation, ShapeFill, MAX_TILE_EXTENT_EMU,
    MIN_TILE_EXTENT_EMU,
};
use iqleb_core::slide_render::Op;

use super::bitmap_fills::{fill_of, shape};
use super::support::{constructs, deck_with_slide, read_parts, scene_of, set, with_image, Parts};

fn picture() -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(192, 96, image::Rgba([10, 20, 30, 255]))
        .write_to(&mut bytes, image::ImageFormat::Png)
        .expect("encode a PNG");
    bytes.into_inner()
}

fn deck(tile: &str) -> Parts {
    let shape = shape(&format!(
        "<a:blipFill><a:blip r:embed=\"rPic\"/>{tile}</a:blipFill>"
    ));
    let mut parts = with_image(deck_with_slide("", &shape));
    set(&mut parts, "ppt/media/image1.png", picture());
    parts
}

fn read_tile(tile: &str) -> (Presentation, Option<BitmapTile>) {
    let presentation = read_parts(&deck(tile));
    let tile = match fill_of(&presentation) {
        ShapeFill::Bitmap(BitmapFill {
            mode: BitmapMode::Tile(tile),
            ..
        }) => Some(tile),
        _ => None,
    };
    (presentation, tile)
}

#[test]
fn a_tile_scales_the_natural_size_and_keeps_its_offset() {
    let (presentation, tile) = read_tile(
        "<a:tile tx=\"12700\" ty=\"-25400\" sx=\"50000\" sy=\"200000\" flip=\"none\" algn=\"tl\"/>",
    );
    assert_eq!(
        tile,
        Some(BitmapTile {
            width_emu: 914_400,
            height_emu: 1_828_800,
            offset_x_emu: 12_700,
            offset_y_emu: -25_400,
        })
    );
    presentation.validate().unwrap();
    assert!(!constructs(&presentation).contains(&"picture fill"));
}

#[test]
fn a_tile_without_attributes_is_the_natural_size_at_the_origin() {
    let (_, tile) = read_tile("<a:tile/>");
    assert_eq!(
        tile,
        Some(BitmapTile {
            width_emu: 1_828_800,
            height_emu: 914_400,
            offset_x_emu: 0,
            offset_y_emu: 0,
        })
    );
}

#[test]
fn tile_scales_and_offsets_are_clamped_at_n_n_plus_one_and_eight_n() {
    let natural = 1_828_800i64;
    let at_maximum = (MAX_TILE_EXTENT_EMU as f64 / natural as f64 * 100_000.0).round() as i64;
    for (scale, offset) in [
        (at_maximum, MAX_TILE_EXTENT_EMU),
        (at_maximum + 1, MAX_TILE_EXTENT_EMU + 1),
        (at_maximum * 8, MAX_TILE_EXTENT_EMU * 8),
        (i64::MAX / 4, i64::MAX),
    ] {
        let (presentation, tile) = read_tile(&format!(
            "<a:tile tx=\"{offset}\" ty=\"-{offset}\" sx=\"{scale}\" sy=\"{scale}\"/>"
        ));
        let tile = tile.expect("a tile");
        assert!(tile.width_emu <= MAX_TILE_EXTENT_EMU, "{scale}");
        assert_eq!(
            tile.offset_x_emu,
            MAX_TILE_EXTENT_EMU.min(offset),
            "{offset}"
        );
        assert_eq!(
            tile.offset_y_emu,
            -MAX_TILE_EXTENT_EMU.min(offset),
            "{offset}"
        );
        presentation.validate().unwrap();
    }
    for scale in [0, -1, i64::MIN / 2] {
        let (presentation, tile) = read_tile(&format!("<a:tile sx=\"{scale}\" sy=\"{scale}\"/>"));
        let tile = tile.expect("a tile");
        assert_eq!(tile.width_emu, MIN_TILE_EXTENT_EMU, "{scale}");
        assert_eq!(tile.height_emu, MIN_TILE_EXTENT_EMU, "{scale}");
        presentation.validate().unwrap();
    }
}

#[test]
fn a_flip_or_alignment_is_noted_and_the_tile_kept() {
    for attributes in [r#"flip="x""#, r#"algn="ctr""#] {
        let (presentation, tile) = read_tile(&format!("<a:tile {attributes}/>"));
        assert!(tile.is_some(), "{attributes}");
        assert!(constructs(&presentation).contains(&"picture fill"));
    }
}

#[test]
fn a_tiled_fill_renders_one_tiled_op() {
    let presentation = read_parts(&deck("<a:tile sx=\"100000\" sy=\"100000\"/>"));
    let scene = scene_of(&presentation);
    let tiled: Vec<_> = scene.pages[0]
        .ops
        .iter()
        .filter(|op| matches!(op, Op::Tiled(_)))
        .collect();
    assert_eq!(tiled.len(), 1);
}
