use iqleb_core::rich_content::{
    HatchFill, PathCommand, Presentation, ShapeFill, ShapeGeometry, ShapePath,
};
use iqleb_core::slide_render::{Op, Segment};

use super::support::*;

const RED: [u8; 4] = [200, 30, 60, 255];

fn deck(geometry: ShapeGeometry, fill: ShapeFill) -> Presentation {
    one_slide(vec![object(
        Some(bounds(100.0, 100.0, 200.0, 200.0)),
        shape(geometry, fill, None, None),
    )])
}

fn close(left: &Segment, right: &Segment) -> bool {
    let near = |a: f32, b: f32| (a - b).abs() < 0.01;
    match (left, right) {
        (Segment::Move(a, b), Segment::Move(c, d)) | (Segment::Line(a, b), Segment::Line(c, d)) => {
            near(*a, *c) && near(*b, *d)
        }
        (Segment::Cubic(a, b, c, d, e, f), Segment::Cubic(g, h, i, j, k, l)) => {
            [(a, g), (b, h), (c, i), (d, j), (e, k), (f, l)]
                .iter()
                .all(|(x, y)| near(**x, **y))
        }
        (Segment::Close, Segment::Close) => true,
        _ => false,
    }
}

#[test]
fn path_coordinates_are_scaled_into_the_frame() {
    let geometry = ShapeGeometry::Path(ShapePath {
        width: 100,
        height: 50,
        commands: vec![
            PathCommand::Move(point(0, 0)),
            PathCommand::Line(point(100, 0)),
            PathCommand::Cubic(point(100, 25), point(50, 50), point(0, 50)),
            PathCommand::Close,
        ],
    });
    let presentation = one_slide(vec![object(
        Some(bounds(10.0, 20.0, 200.0, 100.0)),
        shape(geometry, ShapeFill::Solid(rgb(1, 2, 3)), None, None),
    )]);
    let scene = scene(&presentation);
    let Op::Path(path) = &scene.pages[0].ops[0] else {
        panic!("expected a path op")
    };
    let expected = [
        Segment::Move(10.0, 20.0),
        Segment::Line(210.0, 20.0),
        Segment::Cubic(210.0, 70.0, 110.0, 120.0, 10.0, 120.0),
        Segment::Close,
    ];
    assert_eq!(path.segments.len(), expected.len());
    assert!(path
        .segments
        .iter()
        .zip(&expected)
        .all(|(a, b)| close(a, b)));
}

#[test]
fn the_raster_back_end_fills_only_inside_the_path() {
    let presentation = deck(triangle(), ShapeFill::Solid(rgb(200, 30, 60)));
    assert_eq!(pixel(&presentation, 120, 120), RED);
    assert_eq!(pixel(&presentation, 280, 280), WHITE);
}

#[test]
fn the_pdf_back_end_writes_the_path() {
    let curved = ShapeGeometry::Path(ShapePath {
        width: 100,
        height: 100,
        commands: vec![
            PathCommand::Move(point(0, 0)),
            PathCommand::Line(point(100, 0)),
            PathCommand::Cubic(point(100, 50), point(50, 100), point(0, 100)),
            PathCommand::Close,
        ],
    });
    let presentation = deck(curved, ShapeFill::Solid(rgb(200, 30, 60)));
    let content = content_streams(&pdf_bytes(&scene(&presentation)));
    assert!(content.contains("100 305 m\n"), "{content}");
    assert!(content.contains("300 305 l\n"), "{content}");
    assert!(content.contains("300 205 200 105 100 105 c\n"), "{content}");
    assert!(content.contains("h\nf\n"), "{content}");
}

#[test]
fn a_hatch_is_clipped_to_the_path() {
    let hatch = ShapeFill::Hatch(HatchFill {
        color: rgb(0, 0, 0),
        background: Some(rgb(200, 30, 60)),
        angle_tenths: 0,
        spacing_emu: 12_700,
        crossed: false,
    });
    let presentation = deck(triangle(), hatch);
    assert_eq!(pixel(&presentation, 280, 280), WHITE);
    assert_ne!(pixel(&presentation, 120, 120), WHITE);
    let scene = scene(&presentation);
    assert!(counts(&scene.pages[0].ops).contains_key("hatch"));
}
