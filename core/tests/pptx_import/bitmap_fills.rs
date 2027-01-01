use iqleb_core::rich_content::{BitmapFill, BitmapMode, MediaId, Presentation, ShapeFill};
use iqleb_core::slide_render::Op;

use super::support::{
    constructs, deck_with_slide, named, read_parts, scene_of, set, shape_content, with_image, Parts,
};

const STRETCH: &str = "<a:stretch><a:fillRect/></a:stretch>";

fn blip(embed: &str, extra: &str, mode: &str) -> String {
    format!("<a:blipFill><a:blip r:embed=\"{embed}\"/>{extra}{mode}</a:blipFill>")
}

pub(super) fn shape(fill: &str) -> String {
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"20\" name=\"Bitmap\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"1270000\" y=\"1270000\"/><a:ext cx=\"2540000\" cy=\"2540000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>{fill}</p:spPr></p:sp>"
    )
}

fn deck(fill: &str) -> Parts {
    with_image(deck_with_slide("", &shape(fill)))
}

pub(super) fn fill_of(presentation: &Presentation) -> ShapeFill {
    shape_content(named(presentation, 0, "Bitmap")).fill.clone()
}

#[test]
fn a_stretched_blip_fill_is_modelled_with_its_picture() {
    let presentation = read_parts(&deck(&blip("rPic", "", STRETCH)));
    assert_eq!(
        fill_of(&presentation),
        ShapeFill::Bitmap(BitmapFill {
            media: MediaId("ppt/media/image1.png".to_owned()),
            mode: BitmapMode::Stretch,
        })
    );
    assert!(presentation
        .media
        .contains_key(&MediaId("ppt/media/image1.png".to_owned())));
    presentation.validate().unwrap();
    assert!(!constructs(&presentation).contains(&"picture fill"));
}

#[test]
fn a_blip_fill_renders_an_image_clipped_to_the_outline() {
    let presentation = read_parts(&deck(&blip("rPic", "", STRETCH)));
    let scene = scene_of(&presentation);
    let image = scene.pages[0]
        .ops
        .iter()
        .find_map(|op| match op {
            Op::Image(image) => Some(image),
            _ => None,
        })
        .expect("the fill is drawn");
    assert!(image.outline.is_some());
    assert!((image.matrix.a - 200.0).abs() < 0.01 && (image.matrix.d - 200.0).abs() < 0.01);
}

#[test]
fn a_slide_background_can_be_a_blip_fill() {
    let background = format!(
        "<p:bg><p:bgPr>{}<a:effectLst/></p:bgPr></p:bg>",
        blip("rPic", "", STRETCH)
    );
    let presentation = read_parts(&with_image(deck_with_slide(&background, "")));
    assert!(matches!(
        presentation.slides[0].background,
        Some(ShapeFill::Bitmap(_))
    ));
    presentation.validate().unwrap();
}

#[test]
fn a_crop_or_effect_on_the_fill_is_noted_and_the_fill_kept() {
    let presentation = read_parts(&deck(&blip("rPic", "<a:srcRect l=\"10000\"/>", STRETCH)));
    assert!(matches!(fill_of(&presentation), ShapeFill::Bitmap(_)));
    assert!(constructs(&presentation).contains(&"picture fill"));
}

#[test]
fn an_unreadable_blip_fill_is_recorded_by_kind_with_a_warning() {
    let picture = ShapeFill::Unsupported("picture".to_owned());
    for fill in [
        blip("rMissing", "", STRETCH),
        blip("", "", STRETCH),
        blip("rPic", "", ""),
        "<a:blipFill/>".to_owned(),
    ] {
        let presentation = read_parts(&deck(&fill));
        assert_eq!(fill_of(&presentation), picture, "{fill}");
        assert!(constructs(&presentation).contains(&"picture fill"));
        presentation.validate().unwrap();
    }
}

#[test]
fn a_relationship_that_is_not_a_picture_is_recorded_by_kind() {
    let mut parts = deck(&blip("rPic", "", STRETCH));
    let name = "ppt/slides/_rels/slide1.xml.rels";
    let rels = super::support::text_of(&parts, name).replace("../media/image1.png", "slide1.xml");
    set(&mut parts, name, rels);
    let presentation = read_parts(&parts);
    assert_eq!(
        fill_of(&presentation),
        ShapeFill::Unsupported("picture".to_owned())
    );
}

#[test]
fn a_damaged_picture_does_not_refuse_the_deck() {
    let mut parts = deck(&blip("rPic", "", STRETCH));
    let mut damaged = b"\x89PNG\r\n\x1a\n".to_vec();
    damaged.extend_from_slice(&[0xFF; 40]);
    set(&mut parts, "ppt/media/image1.png", damaged);
    let presentation = read_parts(&parts);
    assert_eq!(
        fill_of(&presentation),
        ShapeFill::Unsupported("picture".to_owned())
    );
    presentation.validate().unwrap();
}

#[test]
fn shapes_sharing_a_picture_share_one_media_entry() {
    let two = shape(&blip("rPic", "", STRETCH)) + &shape(&blip("rPic", "", STRETCH));
    let presentation = read_parts(&with_image(deck_with_slide("", &two)));
    assert_eq!(
        presentation
            .media
            .keys()
            .filter(|id| id.0 == "ppt/media/image1.png")
            .count(),
        1
    );
}
