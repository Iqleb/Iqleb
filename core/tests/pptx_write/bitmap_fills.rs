use crate::common::rich::PNG;
use iqleb_core::rich_content::{
    read_pptx, BitmapFill, BitmapMode, BitmapTile, EmbeddedMedia, MediaId, Presentation,
    PresetGeometry, ShapeFill, ShapeGeometry,
};

use super::support::{only_shape, part_text, parts, shape_deck, written};

fn media_id() -> MediaId {
    MediaId("ppt/media/image1.png".to_owned())
}

fn bitmap() -> ShapeFill {
    ShapeFill::Bitmap(BitmapFill {
        media: media_id(),
        mode: BitmapMode::Stretch,
    })
}

fn deck(fill: ShapeFill, background: Option<ShapeFill>, media: &[u8]) -> Presentation {
    let mut presentation = shape_deck(ShapeGeometry::Preset(PresetGeometry::Rectangle), fill, None);
    presentation.slides[0].background = background;
    presentation.media.insert(
        media_id(),
        EmbeddedMedia {
            media_type: "image/png".to_owned(),
            bytes: media.to_vec(),
        },
    );
    presentation
}

#[test]
fn a_bitmap_fill_is_written_with_its_image_relationship() {
    let (_directory, _path, bytes) = written(&deck(bitmap(), None, PNG));
    let parts = parts(&bytes);
    let slide = part_text(&parts, "ppt/slides/slide1.xml");
    assert!(slide.contains(
        "<a:blipFill><a:blip r:embed=\"rId2\"/><a:stretch><a:fillRect/></a:stretch></a:blipFill>"
    ));
    let relationships = part_text(&parts, "ppt/slides/_rels/slide1.xml.rels");
    assert!(relationships.contains("Id=\"rId2\""));
    assert!(relationships.contains("Target=\"../media/image1.png\""));
    assert!(parts.iter().any(|(name, _)| name == "ppt/media/image1.png"));
}

#[test]
fn a_written_bitmap_fill_reads_back_to_the_same_fill() {
    let (_directory, path, _bytes) = written(&deck(bitmap(), Some(bitmap()), PNG));
    let reread = read_pptx(&path).expect("reads back").presentation;
    assert_eq!(only_shape(&reread).fill, bitmap());
    assert_eq!(reread.slides[0].background, Some(bitmap()));
    reread.validate().unwrap();
}

#[test]
fn a_shape_and_a_background_share_one_media_part_and_relationship() {
    let (_directory, _path, bytes) = written(&deck(bitmap(), Some(bitmap()), PNG));
    let parts = parts(&bytes);
    let relationships = part_text(&parts, "ppt/slides/_rels/slide1.xml.rels");
    assert_eq!(relationships.matches("/image\"").count(), 1);
    assert_eq!(
        parts
            .iter()
            .filter(|(name, _)| name.starts_with("ppt/media/"))
            .count(),
        1
    );
}

#[test]
fn a_picture_that_cannot_be_written_is_omitted_with_a_diagnostic() {
    let mut presentation = deck(bitmap(), Some(bitmap()), PNG);
    presentation
        .media
        .get_mut(&media_id())
        .expect("media")
        .media_type = "image/gif".to_owned();
    let (_directory, path, bytes) = written(&presentation);
    let slide = part_text(&parts(&bytes), "ppt/slides/slide1.xml");
    assert!(!slide.contains("blipFill"));
    let reread = read_pptx(&path).expect("reads back").presentation;
    assert_eq!(only_shape(&reread).fill, ShapeFill::None);
    assert_eq!(reread.slides[0].background, None);
}

fn tiled_deck() -> Presentation {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(192, 96, image::Rgba([10, 20, 30, 255]))
        .write_to(&mut bytes, image::ImageFormat::Png)
        .expect("encode a PNG");
    deck(
        ShapeFill::Bitmap(BitmapFill {
            media: media_id(),
            mode: BitmapMode::Tile(BitmapTile {
                width_emu: 914_400,
                height_emu: 457_200,
                offset_x_emu: 12_700,
                offset_y_emu: -25_400,
            }),
        }),
        None,
        &bytes.into_inner(),
    )
}

#[test]
fn a_tiled_fill_is_written_as_a_tile_and_reads_back_unchanged() {
    let presentation = tiled_deck();
    let (_directory, path, bytes) = written(&presentation);
    let slide = part_text(&parts(&bytes), "ppt/slides/slide1.xml");
    assert!(slide.contains(
        "<a:tile tx=\"12700\" ty=\"-25400\" sx=\"50000\" sy=\"50000\" flip=\"none\" algn=\"tl\"/>"
    ));
    let reread = read_pptx(&path).expect("reads back").presentation;
    assert_eq!(only_shape(&reread).fill, only_shape(&presentation).fill);
    reread.validate().unwrap();
}
