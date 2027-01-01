use super::support::*;
use iqleb_core::rich_content::{
    BitmapFill, BitmapMode, BitmapTile, Presentation, ShapeFill, MAX_TILE_EXTENT_EMU,
    MIN_TILE_EXTENT_EMU,
};
use iqleb_core::slide_render::Op;

const IMAGE: &str = "<draw:fill-image draw:name=\"Img\" xlink:href=\"Pictures/a.png\"/>";

fn read_tiled(properties: &str) -> Presentation {
    let automatic = format!(
        "<style:style style:name=\"gr1\" style:family=\"graphic\"><style:graphic-properties draw:fill=\"bitmap\" draw:fill-image-name=\"Img\" {properties}/></style:style>"
    );
    let shape = "<draw:custom-shape draw:style-name=\"gr1\" svg:x=\"0cm\" svg:y=\"0cm\" svg:width=\"4cm\" svg:height=\"3cm\"><draw:enhanced-geometry draw:type=\"rectangle\"/></draw:custom-shape>";
    Odp::new(&automatic, &page("A", shape))
        .with_styles(styles(IMAGE, "", MASTER))
        .with_extra("Pictures/a.png", real_png())
        .read()
        .expect("read odp")
}

fn tile_of(deck: &Presentation) -> BitmapTile {
    match fill_of(deck) {
        ShapeFill::Bitmap(BitmapFill {
            mode: BitmapMode::Tile(tile),
            ..
        }) => tile,
        other => panic!("not a tiled bitmap: {other:?}"),
    }
}

#[test]
fn a_repeated_bitmap_is_a_tile_of_the_authored_size() {
    let deck = read_tiled(
        "style:repeat=\"repeat\" draw:fill-image-width=\"2cm\" draw:fill-image-height=\"1cm\"",
    );
    assert_eq!(
        tile_of(&deck),
        BitmapTile {
            width_emu: 720_000,
            height_emu: 360_000,
            offset_x_emu: 0,
            offset_y_emu: 0,
        }
    );
    deck.validate().unwrap();
    assert!(!constructs(&deck).contains(&"bitmap fill"));
}

#[test]
fn a_missing_repeat_defaults_to_tiling_at_the_picture_size_within_the_bounds() {
    let deck = read_tiled("");
    let tile = tile_of(&deck);
    assert_eq!(
        (tile.width_emu, tile.height_emu),
        (MIN_TILE_EXTENT_EMU, MIN_TILE_EXTENT_EMU)
    );
}

#[test]
fn the_reference_point_offsets_are_shares_of_the_tile() {
    let deck = read_tiled(
        "style:repeat=\"repeat\" draw:fill-image-width=\"2cm\" draw:fill-image-height=\"1cm\" draw:fill-image-ref-point-x=\"50%\" draw:fill-image-ref-point-y=\"-25%\"",
    );
    let tile = tile_of(&deck);
    assert_eq!((tile.offset_x_emu, tile.offset_y_emu), (360_000, -90_000));
}

#[test]
fn tile_sizes_and_offsets_are_clamped_at_n_n_plus_one_and_eight_n() {
    let maximum_cm = MAX_TILE_EXTENT_EMU as f64 / 360_000.0;
    for scale in [1.0, 1.0 + 1e-6, 8.0] {
        let size = format!("{}cm", maximum_cm * scale);
        let deck = read_tiled(&format!(
            "style:repeat=\"repeat\" draw:fill-image-width=\"{size}\" draw:fill-image-height=\"{size}\" draw:fill-image-ref-point-x=\"{}%\" draw:fill-image-ref-point-y=\"-{}%\"",
            100.0 * scale,
            100.0 * scale
        ));
        let tile = tile_of(&deck);
        assert_eq!(tile.width_emu, MAX_TILE_EXTENT_EMU, "{scale}");
        assert_eq!(tile.height_emu, MAX_TILE_EXTENT_EMU, "{scale}");
        assert_eq!(tile.offset_x_emu, MAX_TILE_EXTENT_EMU, "{scale}");
        assert_eq!(tile.offset_y_emu, -MAX_TILE_EXTENT_EMU, "{scale}");
        deck.validate().unwrap();
    }
    let tiny = read_tiled(
        "style:repeat=\"repeat\" draw:fill-image-width=\"0.0001mm\" draw:fill-image-height=\"0cm\"",
    );
    assert_eq!(tile_of(&tiny).width_emu, MIN_TILE_EXTENT_EMU);
    assert_eq!(tile_of(&tiny).height_emu, MIN_TILE_EXTENT_EMU);
}

#[test]
fn what_a_tile_cannot_express_is_noted_and_the_tile_kept() {
    for properties in [
        "style:repeat=\"repeat\" draw:fill-image-width=\"50%\"",
        "style:repeat=\"repeat\" draw:fill-image-ref-point=\"center\"",
        "style:repeat=\"repeat\" draw:tile-repeat-offset=\"50% horizontal\"",
    ] {
        let deck = read_tiled(properties);
        assert!(matches!(tile_of(&deck), BitmapTile { .. }));
        assert!(constructs(&deck).contains(&"bitmap fill"), "{properties}");
    }
}

#[test]
fn a_bitmap_drawn_once_is_recorded_by_kind_with_a_warning() {
    let deck = read_tiled("style:repeat=\"no-repeat\"");
    assert_eq!(fill_of(&deck), ShapeFill::Unsupported("bitmap".to_owned()));
    assert!(constructs(&deck).contains(&"bitmap fill"));
}

#[test]
fn a_tiled_bitmap_renders_one_tiled_op() {
    let deck = read_tiled(
        "style:repeat=\"repeat\" draw:fill-image-width=\"1cm\" draw:fill-image-height=\"1cm\"",
    );
    let scene = scene_of(&deck);
    assert_eq!(
        scene.pages[0]
            .ops
            .iter()
            .filter(|op| matches!(op, Op::Tiled(_)))
            .count(),
        1
    );
}
