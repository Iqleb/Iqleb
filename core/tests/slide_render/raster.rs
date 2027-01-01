use iqleb_core::rich_content::{
    ObjectContent, ObjectFrame, PictureCrop, PresetGeometry, ShapeFill, ShapeGeometry,
};
use iqleb_core::slide_render::RasterImage;
use iqleb_core::ConversionCancellation;

use super::support::*;

const DPI: f32 = 96.0;

fn render(presentation: &iqleb_core::rich_content::Presentation, dpi: f32) -> RasterImage {
    scene(presentation)
        .rasterise(0, dpi, &ConversionCancellation::new())
        .expect("the slide rasterises")
}

fn pixel(image: &RasterImage, x_pt: f32, y_pt: f32) -> [u8; 4] {
    let scale = DPI / 72.0;
    let (x, y) = ((x_pt * scale) as usize, (y_pt * scale) as usize);
    let at = (y * image.width as usize + x) * 4;
    [
        image.rgba[at],
        image.rgba[at + 1],
        image.rgba[at + 2],
        image.rgba[at + 3],
    ]
}

#[test]
fn the_image_size_follows_the_slide_size_and_the_resolution() {
    let presentation = one_slide(vec![]);
    let at_96 = render(&presentation, 96.0);
    assert_eq!((at_96.width, at_96.height), (960, 540));
    assert_eq!(at_96.rgba.len(), 960 * 540 * 4);
    let at_144 = render(&presentation, 144.0);
    assert_eq!((at_144.width, at_144.height), (1440, 810));
}

#[test]
fn an_empty_slide_is_opaque_white() {
    let image = render(&one_slide(vec![]), DPI);
    assert!(image
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .all(|pixel| *pixel == WHITE));
}

#[test]
fn a_filled_rectangle_covers_exactly_its_frame() {
    let presentation = one_slide(vec![rectangle(
        bounds(100.0, 100.0, 200.0, 100.0),
        rgb(200, 30, 60),
    )]);
    let image = render(&presentation, DPI);
    assert_eq!(pixel(&image, 200.0, 150.0), [200, 30, 60, 255]);
    assert_eq!(pixel(&image, 99.0, 150.0), WHITE);
    assert_eq!(pixel(&image, 301.0, 150.0), WHITE);
    assert_eq!(pixel(&image, 200.0, 99.0), WHITE);
    assert_eq!(pixel(&image, 200.0, 201.0), WHITE);
}

#[test]
fn later_objects_paint_over_earlier_ones() {
    let presentation = one_slide(vec![
        rectangle(bounds(0.0, 0.0, 200.0, 200.0), rgb(255, 0, 0)),
        rectangle(bounds(100.0, 100.0, 200.0, 200.0), rgb(0, 0, 255)),
    ]);
    let image = render(&presentation, DPI);
    assert_eq!(pixel(&image, 50.0, 50.0), [255, 0, 0, 255]);
    assert_eq!(pixel(&image, 150.0, 150.0), [0, 0, 255, 255]);
}

#[test]
fn a_rotated_bar_covers_the_turned_area() {
    let frame = ObjectFrame {
        bounds: Some(bounds(100.0, 100.0, 200.0, 20.0)),
        rotation_60000ths: 90 * 60_000,
        ..ObjectFrame::default()
    };
    let presentation = one_slide(vec![framed(
        frame,
        shape(
            ShapeGeometry::Preset(PresetGeometry::Rectangle),
            ShapeFill::Solid(rgb(0, 0, 0)),
            None,
            None,
        ),
    )]);
    let image = render(&presentation, DPI);
    assert_eq!(pixel(&image, 200.0, 120.0), [0, 0, 0, 255]);
    assert_eq!(pixel(&image, 200.0, 200.0), [0, 0, 0, 255]);
    assert_eq!(pixel(&image, 130.0, 110.0), WHITE);
    assert_eq!(pixel(&image, 270.0, 110.0), WHITE);
}

#[test]
fn strokes_are_drawn_with_the_authored_colour_and_width() {
    let presentation = one_slide(vec![object(
        Some(bounds(100.0, 100.0, 200.0, 100.0)),
        shape(
            ShapeGeometry::Preset(PresetGeometry::Rectangle),
            ShapeFill::None,
            Some(stroke(rgb(0, 128, 0), 6.0)),
            None,
        ),
    )]);
    let image = render(&presentation, DPI);
    assert_eq!(pixel(&image, 200.0, 100.0), [0, 128, 0, 255]);
    assert_eq!(pixel(&image, 200.0, 150.0), WHITE);
}

#[test]
fn text_paints_dark_pixels_inside_its_box_only() {
    let presentation = one_slide(vec![text_box(
        bounds(100.0, 100.0, 300.0, 60.0),
        vec![plain("Hello world")],
    )]);
    let image = render(&presentation, DPI);
    let scale = DPI / 72.0;
    let dark_in = |x0: f32, y0: f32, x1: f32, y1: f32| {
        let mut dark = 0;
        for y in (y0 * scale) as usize..(y1 * scale) as usize {
            for x in (x0 * scale) as usize..(x1 * scale) as usize {
                if image.rgba[(y * image.width as usize + x) * 4] < 128 {
                    dark += 1;
                }
            }
        }
        dark
    };
    assert!(dark_in(100.0, 100.0, 400.0, 160.0) > 150);
    assert_eq!(dark_in(0.0, 200.0, 720.0, 405.0), 0);
}

fn quadrants() -> Vec<u8> {
    png(2, 2, |x, y| match (x, y) {
        (0, 0) => [255, 0, 0, 255],
        (1, 0) => [0, 255, 0, 255],
        (0, 1) => [0, 0, 255, 255],
        _ => [255, 255, 0, 255],
    })
}

fn picture_deck(
    frame: ObjectFrame,
    flip: (bool, bool),
    rotation: u16,
) -> iqleb_core::rich_content::Presentation {
    let mut presentation = one_slide(vec![]);
    let mut image = picture(&mut presentation, "q.png", quadrants(), "image/png");
    image.flip_horizontal = flip.0;
    image.flip_vertical = flip.1;
    image.rotation_degrees = rotation;
    presentation.slides[0]
        .elements
        .push(framed(frame, ObjectContent::Picture(image)));
    presentation
}

fn square() -> ObjectFrame {
    ObjectFrame {
        bounds: Some(bounds(100.0, 100.0, 100.0, 100.0)),
        ..ObjectFrame::default()
    }
}

fn corners(image: &RasterImage) -> [[u8; 4]; 4] {
    [
        pixel(image, 110.0, 110.0),
        pixel(image, 190.0, 110.0),
        pixel(image, 110.0, 190.0),
        pixel(image, 190.0, 190.0),
    ]
}

const GREEN: [u8; 4] = [0, 255, 0, 255];
const YELLOW: [u8; 4] = [255, 255, 0, 255];

#[test]
fn a_picture_fills_its_frame_in_reading_order() {
    let image = render(&picture_deck(square(), (false, false), 0), DPI);
    assert_eq!(corners(&image), [RED, GREEN, BLUE, YELLOW]);
    assert_eq!(pixel(&image, 99.0, 150.0), WHITE);
    assert_eq!(pixel(&image, 201.0, 150.0), WHITE);
}

#[test]
fn flips_mirror_the_picture() {
    let horizontal = render(&picture_deck(square(), (true, false), 0), DPI);
    assert_eq!(corners(&horizontal), [GREEN, RED, YELLOW, BLUE]);
    let vertical = render(&picture_deck(square(), (false, true), 0), DPI);
    assert_eq!(corners(&vertical), [BLUE, YELLOW, RED, GREEN]);
    let frame_flip = ObjectFrame {
        flip_horizontal: true,
        ..square()
    };
    let from_frame = render(&picture_deck(frame_flip, (false, false), 0), DPI);
    assert_eq!(corners(&from_frame), [GREEN, RED, YELLOW, BLUE]);
}

#[test]
fn rotation_turns_the_picture_clockwise() {
    let frame = ObjectFrame {
        rotation_60000ths: 90 * 60_000,
        ..square()
    };
    let image = render(&picture_deck(frame, (false, false), 0), DPI);
    assert_eq!(corners(&image), [BLUE, RED, YELLOW, GREEN]);
}

#[test]
fn the_picture_rotation_field_turns_it_too() {
    let image = render(&picture_deck(square(), (false, false), 180), DPI);
    assert_eq!(corners(&image), [YELLOW, BLUE, GREEN, RED]);
}

#[test]
fn a_translucent_picture_blends_with_the_white_page() {
    let mut presentation = one_slide(vec![]);
    let image = picture(
        &mut presentation,
        "t.png",
        png(2, 2, |_, _| [0, 0, 0, 128]),
        "image/png",
    );
    presentation.slides[0].elements.push(object(
        Some(bounds(100.0, 100.0, 100.0, 100.0)),
        ObjectContent::Picture(image),
    ));
    let rendered = render(&presentation, DPI);
    let [r, g, b, a] = pixel(&rendered, 150.0, 150.0);
    assert_eq!(a, 255);
    assert!((120..136).contains(&r) && r == g && g == b, "{r} {g} {b}");
}

#[test]
fn placeholders_are_hatched_and_labelled() {
    let presentation = one_slide(vec![unsupported(
        bounds(100.0, 100.0, 200.0, 120.0),
        iqleb_core::rich_content::UnsupportedKind::Chart,
    )]);
    let image = render(&presentation, DPI);
    let colours: std::collections::BTreeSet<[u8; 3]> = image
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|pixel| [pixel[0], pixel[1], pixel[2]])
        .collect();
    assert!(colours.contains(&[235, 235, 235]), "the grey fill");
    assert!(colours.len() > 5, "hatch and label add shades");
}

fn cropped_deck(crop: PictureCrop) -> iqleb_core::rich_content::Presentation {
    let mut presentation = picture_deck(square(), (false, false), 0);
    match &mut presentation.slides[0].elements[0] {
        iqleb_core::rich_content::SlideElement::Object(object) => {
            object.detail.crop = Some(crop);
        }
        other => panic!("{other:?}"),
    }
    presentation
}

#[test]
fn a_crop_keeps_the_chosen_part_of_the_picture_inside_the_frame() {
    let image = render(
        &cropped_deck(PictureCrop {
            left_thousandths: 50_000,
            top_thousandths: 50_000,
            ..PictureCrop::default()
        }),
        DPI,
    );
    assert_eq!(corners(&image), [YELLOW; 4]);
    for (x, y) in [(99.0, 150.0), (201.0, 150.0), (150.0, 99.0), (150.0, 201.0)] {
        assert_eq!(pixel(&image, x, y), WHITE, "{x} {y}");
    }
    let half = render(
        &cropped_deck(PictureCrop {
            right_thousandths: 50_000,
            ..PictureCrop::default()
        }),
        DPI,
    );
    assert_eq!(corners(&half), [RED, RED, BLUE, BLUE]);
    assert_eq!(pixel(&half, 201.0, 150.0), WHITE);
}

#[test]
fn a_cropped_scene_carries_the_frame_as_the_clip() {
    let presentation = cropped_deck(PictureCrop {
        left_thousandths: 25_000,
        ..PictureCrop::default()
    });
    let scene = scene(&presentation);
    let clip = scene.pages[0]
        .ops
        .iter()
        .find_map(|op| match op {
            iqleb_core::slide_render::Op::Image(image) => image.clip,
            _ => None,
        })
        .expect("a clip");
    assert!((clip.a - 100.0).abs() < 0.01 && (clip.e - 100.0).abs() < 0.01);
}
