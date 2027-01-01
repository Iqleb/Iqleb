use iqleb_core::rich_content::{
    ObjectContent, ObjectFrame, PresetGeometry, ShapeFill, ShapeGeometry,
};
use iqleb_core::slide_render::{Op, Segment};

use super::support::*;

fn first_path<'a>(
    scene: &'a iqleb_core::slide_render::Scene<'_>,
    page: usize,
) -> &'a iqleb_core::slide_render::PathOp {
    scene.pages[page]
        .ops
        .iter()
        .find_map(|op| match op {
            Op::Path(path) => Some(path),
            _ => None,
        })
        .expect("a path is drawn")
}

fn corners(path: &iqleb_core::slide_render::PathOp) -> Vec<(f32, f32)> {
    path.segments
        .iter()
        .filter_map(|segment| match *segment {
            Segment::Move(x, y) | Segment::Line(x, y) => Some((x, y)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_page_has_the_authored_slide_size_in_points() {
    let presentation = one_slide(vec![]);
    let scene = scene(&presentation);
    assert_eq!(scene.pages.len(), 1);
    assert_eq!(
        (scene.pages[0].width, scene.pages[0].height),
        (SLIDE_WIDTH_PT, SLIDE_HEIGHT_PT)
    );
}

#[test]
fn a_slide_without_a_size_takes_the_widescreen_default() {
    let mut presentation = one_slide(vec![]);
    presentation.slide_size = None;
    let scene = scene(&presentation);
    assert_eq!(
        (scene.pages[0].width.round(), scene.pages[0].height.round()),
        (960.0, 540.0)
    );
}

#[test]
fn a_slide_canvas_overrides_the_deck_size() {
    let mut presentation = deck(vec![vec![], vec![]]);
    presentation.slides[1].canvas = Some(iqleb_core::rich_content::CanvasSize {
        width_emu: emu(200.0),
        height_emu: emu(100.0),
    });
    let scene = scene(&presentation);
    assert_eq!(scene.pages[0].width, SLIDE_WIDTH_PT);
    assert_eq!(
        (scene.pages[1].width, scene.pages[1].height),
        (200.0, 100.0)
    );
}

#[test]
fn objects_are_drawn_back_to_front_in_element_order() {
    let presentation = one_slide(vec![
        rectangle(bounds(0.0, 0.0, 100.0, 100.0), rgb(255, 0, 0)),
        rectangle(bounds(50.0, 50.0, 100.0, 100.0), rgb(0, 0, 255)),
    ]);
    let scene = scene(&presentation);
    let fills: Vec<_> = scene.pages[0]
        .ops
        .iter()
        .filter_map(|op| match op {
            Op::Path(path) => path.fill,
            _ => None,
        })
        .collect();
    assert_eq!(fills, vec![rgb(255, 0, 0), rgb(0, 0, 255)]);
}

#[test]
fn a_rectangle_covers_its_frame_in_points() {
    let presentation = one_slide(vec![rectangle(
        bounds(10.0, 20.0, 100.0, 50.0),
        rgb(1, 2, 3),
    )]);
    let scene = scene(&presentation);
    let path = first_path(&scene, 0);
    let mut points = corners(path);
    points.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert_eq!(
        points,
        vec![(10.0, 20.0), (10.0, 70.0), (110.0, 20.0), (110.0, 70.0)]
    );
}

#[test]
fn rotation_turns_a_shape_clockwise_about_its_centre() {
    let frame = ObjectFrame {
        bounds: Some(bounds(100.0, 100.0, 100.0, 20.0)),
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
    let scene = scene(&presentation);
    let mut points = corners(first_path(&scene, 0));
    points.iter_mut().for_each(|point| {
        *point = (point.0.round(), point.1.round());
    });
    points.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert_eq!(
        points,
        vec![(140.0, 60.0), (140.0, 160.0), (160.0, 60.0), (160.0, 160.0)]
    );
}

#[test]
fn a_horizontal_flip_mirrors_an_asymmetric_shape_inside_its_frame() {
    let build = |flip| {
        let frame = ObjectFrame {
            bounds: Some(bounds(0.0, 0.0, 100.0, 100.0)),
            flip_horizontal: flip,
            ..ObjectFrame::default()
        };
        framed(
            frame,
            shape(
                ShapeGeometry::Preset(PresetGeometry::RightTriangle),
                ShapeFill::Solid(rgb(0, 0, 0)),
                None,
                None,
            ),
        )
    };
    let plain = one_slide(vec![build(false)]);
    let flipped = one_slide(vec![build(true)]);
    let (a, b) = (scene(&plain), scene(&flipped));
    let right_angle = |scene| corners(first_path(scene, 0))[0];
    assert_eq!(right_angle(&a), (0.0, 0.0));
    assert_eq!(right_angle(&b), (100.0, 0.0));
}

#[test]
fn every_preset_geometry_draws_a_closed_path_inside_its_frame() {
    use PresetGeometry::*;
    for preset in [
        Rectangle,
        RoundedRectangle,
        Ellipse,
        Triangle,
        RightTriangle,
        Diamond,
        Parallelogram,
        Trapezoid,
        Pentagon,
        Hexagon,
        Octagon,
        Star5,
        RightArrow,
        LeftArrow,
        UpArrow,
        DownArrow,
        Chevron,
    ] {
        let presentation = one_slide(vec![object(
            Some(bounds(40.0, 30.0, 120.0, 80.0)),
            shape(
                ShapeGeometry::Preset(preset),
                ShapeFill::Solid(rgb(9, 9, 9)),
                None,
                None,
            ),
        )]);
        let scene = scene(&presentation);
        let path = first_path(&scene, 0);
        assert_eq!(path.segments.last(), Some(&Segment::Close), "{preset:?}");
        for segment in &path.segments {
            let points: Vec<(f32, f32)> = match *segment {
                Segment::Move(x, y) | Segment::Line(x, y) => vec![(x, y)],
                Segment::Cubic(a, b, c, d, e, f) => vec![(a, b), (c, d), (e, f)],
                Segment::Close => vec![],
            };
            for (x, y) in points {
                assert!(
                    (39.99..=160.01).contains(&x) && (29.99..=110.01).contains(&y),
                    "{preset:?} leaves its frame at ({x}, {y})"
                );
            }
        }
    }
}

#[test]
fn a_line_is_stroked_corner_to_corner_with_the_authored_width() {
    let presentation = one_slide(vec![object(
        Some(bounds(10.0, 10.0, 90.0, 40.0)),
        shape(
            ShapeGeometry::Line,
            ShapeFill::None,
            Some(stroke(rgb(0, 128, 0), 3.0)),
            None,
        ),
    )]);
    let scene = scene(&presentation);
    let path = first_path(&scene, 0);
    assert_eq!(path.fill, None);
    assert_eq!(path.stroke.map(|stroke| stroke.width), Some(3.0));
    assert_eq!(
        path.segments,
        vec![Segment::Move(10.0, 10.0), Segment::Line(100.0, 50.0)]
    );
}

#[test]
fn a_shape_without_fill_or_stroke_draws_no_path() {
    let presentation = one_slide(vec![object(
        Some(bounds(0.0, 0.0, 10.0, 10.0)),
        shape(
            ShapeGeometry::Preset(PresetGeometry::Ellipse),
            ShapeFill::None,
            None,
            None,
        ),
    )]);
    assert!(scene(&presentation).pages[0].ops.is_empty());
}

#[test]
fn group_children_are_drawn_in_order_at_their_absolute_frames() {
    let child = |x, color| match rectangle(bounds(x, 0.0, 10.0, 10.0), color) {
        iqleb_core::rich_content::SlideElement::Object(object) => *object,
        _ => unreachable!(),
    };
    let presentation = one_slide(vec![object(
        Some(bounds(0.0, 0.0, 100.0, 100.0)),
        ObjectContent::Group(vec![child(5.0, rgb(1, 1, 1)), child(50.0, rgb(2, 2, 2))]),
    )]);
    let scene = scene(&presentation);
    let origins: Vec<f32> = scene.pages[0]
        .ops
        .iter()
        .filter_map(|op| match op {
            Op::Path(path) => match path.segments[0] {
                Segment::Move(x, _) => Some(x),
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(origins, vec![5.0, 50.0]);
}

#[test]
fn a_table_draws_a_border_per_cell_and_its_text() {
    use iqleb_core::rich_content::{Paragraph, SimpleTable, SlideElement, TableCell, TableRow};
    let cell = |text: &str| TableCell {
        paragraphs: vec![Paragraph {
            runs: vec![run(text)],
            ..Paragraph::default()
        }],
    };
    let table = SimpleTable {
        rows: vec![
            TableRow {
                cells: vec![cell("a"), cell("b")],
            },
            TableRow {
                cells: vec![cell("c"), cell("d")],
            },
        ],
        ..SimpleTable::default()
    };
    let presentation = one_slide(vec![SlideElement::Table {
        table,
        position: Some(bounds(50.0, 50.0, 300.0, 100.0)),
    }]);
    let scene = scene(&presentation);
    let counts = counts(&scene.pages[0].ops);
    assert_eq!(counts["path"], 4);
    assert_eq!(drawn_text(&scene, 0), "abcd");
}
