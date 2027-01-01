use super::support::*;
use iqleb_core::rich_content::{
    ObjectContent, PathCommand, PathPoint, Presentation, ShapeGeometry, ShapePath,
    MAX_PATH_COMMANDS, MAX_PATH_EXTENT, MAX_PATH_POINTS,
};

const FRAME: &str = "svg:x=\"0cm\" svg:y=\"0cm\" svg:width=\"4cm\" svg:height=\"3cm\"";

fn read_shape(shape: &str) -> Presentation {
    read_pages(&page("A", shape))
}

fn geometry_of(deck: &Presentation) -> ShapeGeometry {
    match &objects(deck, 0)[0].content {
        ObjectContent::Shape(shape) => shape.geometry.clone(),
        other => panic!("not a shape: {other:?}"),
    }
}

fn path_of(deck: &Presentation) -> ShapePath {
    match geometry_of(deck) {
        ShapeGeometry::Path(path) => path,
        other => panic!("not a path: {other:?}"),
    }
}

fn point(x: i32, y: i32) -> PathPoint {
    PathPoint { x, y }
}

fn polygon(points: &str) -> Presentation {
    read_shape(&format!(
        "<draw:polygon {FRAME} svg:viewBox=\"0 0 400 300\" draw:points=\"{points}\"/>"
    ))
}

fn path_d(d: &str) -> Presentation {
    read_shape(&format!(
        "<draw:path {FRAME} svg:viewBox=\"0 0 400 300\" svg:d=\"{d}\"/>"
    ))
}

fn enhanced(kind: &str, path: &str) -> Presentation {
    read_shape(&format!(
        "<draw:custom-shape {FRAME}><draw:enhanced-geometry draw:type=\"{kind}\" svg:viewBox=\"0 0 21600 21600\" draw:enhanced-path=\"{path}\"/></draw:custom-shape>"
    ))
}

fn is_unsupported(deck: &Presentation) -> bool {
    matches!(geometry_of(deck), ShapeGeometry::Unsupported(_))
}

#[test]
fn a_polygon_is_a_closed_path() {
    let deck = polygon("0,0 400,0 200,300");
    assert_eq!(
        path_of(&deck),
        ShapePath {
            width: 400,
            height: 300,
            commands: vec![
                PathCommand::Move(point(0, 0)),
                PathCommand::Line(point(400, 0)),
                PathCommand::Line(point(200, 300)),
                PathCommand::Close,
            ],
        }
    );
    deck.validate().unwrap();
}

#[test]
fn a_polyline_stays_open() {
    let deck = read_shape(&format!(
        "<draw:polyline {FRAME} svg:viewBox=\"0 0 400 300\" draw:points=\"0,0 400,300\"/>"
    ));
    assert_eq!(
        path_of(&deck).commands,
        vec![
            PathCommand::Move(point(0, 0)),
            PathCommand::Line(point(400, 300))
        ]
    );
}

#[test]
fn the_view_box_origin_is_subtracted() {
    let deck = read_shape(&format!(
        "<draw:polygon {FRAME} svg:viewBox=\"100 50 400 300\" draw:points=\"100,50 500,350 300,50\"/>"
    ));
    assert_eq!(
        path_of(&deck).commands,
        vec![
            PathCommand::Move(point(0, 0)),
            PathCommand::Line(point(400, 300)),
            PathCommand::Line(point(200, 0)),
            PathCommand::Close,
        ]
    );
}

#[test]
fn an_svg_path_reads_lines_and_cubics() {
    let deck = path_d("M0 0L400 0C400 100 300 300 200 300Z");
    assert_eq!(
        path_of(&deck).commands,
        vec![
            PathCommand::Move(point(0, 0)),
            PathCommand::Line(point(400, 0)),
            PathCommand::Cubic(point(400, 100), point(300, 300), point(200, 300)),
            PathCommand::Close,
        ]
    );
}

#[test]
fn relative_svg_commands_and_axis_lines_are_resolved() {
    let deck = path_d("m 10,10 l 100,0 0,100 h -50 v -50 c 10,0 20,10 30,20 z");
    assert_eq!(
        path_of(&deck).commands,
        vec![
            PathCommand::Move(point(10, 10)),
            PathCommand::Line(point(110, 10)),
            PathCommand::Line(point(110, 110)),
            PathCommand::Line(point(60, 110)),
            PathCommand::Line(point(60, 60)),
            PathCommand::Cubic(point(70, 60), point(80, 70), point(90, 80)),
            PathCommand::Close,
        ]
    );
}

#[test]
fn an_enhanced_path_is_read_for_a_shape_without_a_known_preset() {
    let deck = enhanced("non-primitive", "M 0 0 L 21600 0 21600 21600 Z N");
    let path = path_of(&deck);
    assert_eq!((path.width, path.height), (21_600, 21_600));
    assert_eq!(
        path.commands,
        vec![
            PathCommand::Move(point(0, 0)),
            PathCommand::Line(point(21_600, 0)),
            PathCommand::Line(point(21_600, 21_600)),
            PathCommand::Close,
        ]
    );
}

#[test]
fn a_known_preset_keeps_its_preset_even_with_an_enhanced_path() {
    let deck = enhanced("ellipse", "M 0 0 L 21600 0 21600 21600 Z N");
    assert!(matches!(geometry_of(&deck), ShapeGeometry::Preset(_)));
}

#[test]
fn constructs_the_path_model_cannot_hold_stay_unsupported() {
    for deck in [
        path_d("M0 0 A 10 10 0 0 1 100 100"),
        path_d("M0 0 Q 10 10 100 100"),
        path_d("L 10 10"),
        path_d(""),
        path_d("M0 0 L 10"),
        path_d("M0 0 L x y"),
        enhanced("non-primitive", "M 0 0 L ?f0 21600 Z N"),
        enhanced("non-primitive", "M 0 0 U 10800 10800 10800 10800 0 360 Z N"),
        polygon("0,0 400"),
        polygon(""),
        read_shape(&format!(
            "<draw:polygon {FRAME} draw:points=\"0,0 400,0 200,300\"/>"
        )),
        read_shape(&format!(
            "<draw:polygon {FRAME} svg:viewBox=\"0 0 0 300\" draw:points=\"0,0 400,0 200,300\"/>"
        )),
    ] {
        assert!(is_unsupported(&deck), "{:?}", geometry_of(&deck));
    }
}

#[test]
fn the_command_count_stops_at_the_limit_for_n_n_plus_one_and_8n() {
    let points = |count: usize| {
        (0..count)
            .map(|index| format!("{},{}", index % 400, index % 300))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let commands = MAX_PATH_COMMANDS;
    let accepted = polygon(&points(commands - 1));
    assert_eq!(path_of(&accepted).commands.len(), commands);
    accepted.validate().unwrap();
    for count in [commands, 8 * commands] {
        assert!(is_unsupported(&polygon(&points(count))), "{count}");
    }
}

#[test]
fn the_point_count_stops_at_the_limit_for_n_n_plus_one_and_8n() {
    let cubics = |count: usize| format!("M0 0{}", " C1 1 2 2 3 3".repeat(count));
    let fit = (MAX_PATH_POINTS - 1) / 3;
    assert_eq!(path_of(&path_d(&cubics(fit))).commands.len(), fit + 1);
    for count in [fit + 1, 8 * fit] {
        assert!(is_unsupported(&path_d(&cubics(count))), "{count}");
    }
}

#[test]
fn the_extent_and_coordinates_stop_at_their_limits() {
    let sized = |extent: u32| {
        read_shape(&format!(
            "<draw:polygon {FRAME} svg:viewBox=\"0 0 {extent} 300\" draw:points=\"0,0 10,10 20,0\"/>"
        ))
    };
    assert_eq!(path_of(&sized(MAX_PATH_EXTENT)).width, MAX_PATH_EXTENT);
    assert!(is_unsupported(&sized(MAX_PATH_EXTENT + 1)));
    assert!(is_unsupported(&sized(8 * MAX_PATH_EXTENT)));
    let far = |coordinate: u32| polygon(&format!("0,0 {coordinate},10 20,0"));
    let limit = iqleb_core::rich_content::MAX_PATH_COORDINATE;
    assert!(matches!(geometry_of(&far(limit)), ShapeGeometry::Path(_)));
    assert!(is_unsupported(&far(limit + 1)));
}

#[test]
fn the_point_limit_is_inclusive() {
    let cubics = " C1 1 2 2 3 3".repeat((MAX_PATH_POINTS - 2) / 3);
    let drawn = |lines: usize| path_d(&format!("M0 0{cubics}{}", " L1 1".repeat(lines)));
    assert!(matches!(geometry_of(&drawn(1)), ShapeGeometry::Path(_)));
    assert!(is_unsupported(&drawn(2)));
}

#[test]
fn a_polygon_or_polyline_needs_two_points() {
    for element in ["polygon", "polyline"] {
        let deck = read_shape(&format!(
            "<draw:{element} {FRAME} svg:viewBox=\"0 0 400 300\" draw:points=\"10,10\"/>"
        ));
        assert!(is_unsupported(&deck), "{element}");
    }
}

#[test]
fn coordinate_pairs_after_a_relative_move_are_relative_lines() {
    let deck = path_d("m 10,10 20,0 0,20");
    assert_eq!(
        path_of(&deck).commands,
        vec![
            PathCommand::Move(point(10, 10)),
            PathCommand::Line(point(30, 10)),
            PathCommand::Line(point(30, 30)),
        ]
    );
    let absolute = path_d("M 10,10 20,0 0,20");
    assert_eq!(
        path_of(&absolute).commands[1..],
        [
            PathCommand::Line(point(20, 0)),
            PathCommand::Line(point(0, 20))
        ]
    );
}
