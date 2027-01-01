use super::support::*;
use iqleb_core::rich_content::{BitmapFill, BitmapMode, MediaId, Presentation, ShapeFill};
use iqleb_core::slide_render::Op;

const IMAGE: &str = "<draw:fill-image draw:name=\"Img\" xlink:href=\"Pictures/a.png\"/>";
const BITMAP: &str = "draw:fill=\"bitmap\" draw:fill-image-name=\"Img\" style:repeat=\"stretch\"";

fn shape(style: &str) -> String {
    format!(
        "<draw:custom-shape draw:style-name=\"{style}\" svg:x=\"0cm\" svg:y=\"0cm\" svg:width=\"4cm\" svg:height=\"3cm\"><draw:enhanced-geometry draw:type=\"rectangle\"/></draw:custom-shape>"
    )
}

fn graphic(name: &str, properties: &str) -> String {
    format!(
        "<style:style style:name=\"{name}\" style:family=\"graphic\"><style:graphic-properties {properties}/></style:style>"
    )
}

fn read_bitmap(named: &str, properties: &str, picture: Option<&[u8]>) -> Presentation {
    let mut odp = Odp::new(&graphic("gr1", properties), &page("A", &shape("gr1")))
        .with_styles(styles(named, "", MASTER));
    if let Some(bytes) = picture {
        odp = odp.with_extra("Pictures/a.png", bytes);
    }
    odp.read().expect("read odp")
}

#[test]
fn a_stretched_bitmap_fill_is_modelled_with_its_picture() {
    let deck = read_bitmap(IMAGE, BITMAP, Some(&real_png()));
    assert_eq!(
        fill_of(&deck),
        ShapeFill::Bitmap(BitmapFill {
            media: MediaId("Pictures/a.png".to_owned()),
            mode: BitmapMode::Stretch,
        })
    );
    assert_eq!(deck.media.len(), 1);
    deck.validate().unwrap();
    assert!(!constructs(&deck).contains(&"bitmap fill"));
}

#[test]
fn a_bitmap_fill_renders_an_image_with_an_outline() {
    let deck = read_bitmap(IMAGE, BITMAP, Some(&real_png()));
    let scene = scene_of(&deck);
    assert!(scene.pages[0]
        .ops
        .iter()
        .any(|op| matches!(op, Op::Image(image) if image.outline.is_some())));
}

#[test]
fn shapes_naming_the_same_image_share_one_media_entry() {
    let shapes = shape("gr1") + &shape("gr1");
    let deck = Odp::new(&graphic("gr1", BITMAP), &page("A", &shapes))
        .with_styles(styles(IMAGE, "", MASTER))
        .with_extra("Pictures/a.png", real_png())
        .read()
        .unwrap();
    assert_eq!(deck.media.len(), 1);
    assert_eq!(objects(&deck, 0).len(), 2);
}

#[test]
fn a_page_background_can_be_a_bitmap() {
    let named = format!("{IMAGE}<style:style style:name=\"dp1\" style:family=\"drawing-page\"><style:drawing-page-properties {BITMAP}/></style:style>");
    let deck = Odp::new(
        "",
        "<draw:page draw:name=\"A\" draw:style-name=\"dp1\" draw:master-page-name=\"Default\"/>",
    )
    .with_styles(styles(&named, "", MASTER))
    .with_extra("Pictures/a.png", real_png())
    .read()
    .unwrap();
    assert!(matches!(
        deck.slides[0].background,
        Some(ShapeFill::Bitmap(_))
    ));
}

#[test]
fn an_unreadable_bitmap_is_recorded_by_kind_with_a_warning() {
    let picture = real_png();
    let unsupported = ShapeFill::Unsupported("bitmap".to_owned());
    let cases: [(&str, &str, Option<&[u8]>); 6] = [
        (IMAGE, BITMAP, None),
        ("", BITMAP, Some(&picture[..])),
        (
            "<draw:fill-image draw:name=\"Img\" xlink:href=\"https://example.org/a.png\"/>",
            BITMAP,
            Some(&picture[..]),
        ),
        (
            "<draw:fill-image draw:name=\"Img\" xlink:href=\"../a.png\"/>",
            BITMAP,
            Some(&picture[..]),
        ),
        (
            "<draw:fill-image draw:name=\"Img\" xlink:href=\"content.xml\"/>",
            BITMAP,
            Some(&picture[..]),
        ),
        (
            IMAGE,
            "draw:fill=\"bitmap\" style:repeat=\"stretch\"",
            Some(&picture[..]),
        ),
    ];
    for (named, properties, picture) in cases {
        let deck = read_bitmap(named, properties, picture);
        assert_eq!(fill_of(&deck), unsupported, "{named} {properties}");
        assert!(constructs(&deck).contains(&"bitmap fill"));
        deck.validate().unwrap();
    }
}

#[test]
fn a_damaged_picture_does_not_refuse_the_deck() {
    let mut damaged = PNG[..8].to_vec();
    damaged.extend_from_slice(&[0xFF; 40]);
    let deck = read_bitmap(IMAGE, BITMAP, Some(&damaged));
    assert_eq!(fill_of(&deck), ShapeFill::Unsupported("bitmap".to_owned()));
    deck.validate().unwrap();
}

#[test]
fn a_picture_in_an_unsupported_format_is_recorded_by_kind() {
    let named = IMAGE.replace("a.png", "a.gif");
    let deck = Odp::new(&graphic("gr1", BITMAP), &page("A", &shape("gr1")))
        .with_styles(styles(&named, "", MASTER))
        .with_extra("Pictures/a.gif", GIF)
        .read()
        .unwrap();
    assert_eq!(fill_of(&deck), ShapeFill::Unsupported("bitmap".to_owned()));
}
