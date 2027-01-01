use iqleb_core::rich_content::{
    ModelValidationError, PathCommand, PathPoint, Presentation, ShapeFill, ShapeGeometry,
    ShapePath, MAX_PATH_COMMANDS, MAX_PATH_COORDINATE, MAX_PATH_EXTENT, MAX_PATH_POINTS,
};

use super::support::{only_shape, read, shape_deck, slide_xml, written};

fn point(x: i32, y: i32) -> PathPoint {
    PathPoint { x, y }
}

fn deck(path: ShapePath) -> Presentation {
    shape_deck(ShapeGeometry::Path(path), ShapeFill::None, None)
}

fn sample() -> ShapePath {
    ShapePath {
        width: 400,
        height: 300,
        commands: vec![
            PathCommand::Move(point(0, 0)),
            PathCommand::Line(point(400, 0)),
            PathCommand::Cubic(point(400, 100), point(300, 300), point(200, 300)),
            PathCommand::Close,
            PathCommand::Move(point(10, 10)),
            PathCommand::Line(point(20, 10)),
        ],
    }
}

fn lines(count: usize) -> ShapePath {
    let mut commands = vec![PathCommand::Move(point(0, 0))];
    commands.extend((1..count).map(|index| PathCommand::Line(point(index as i32 % 400, 1))));
    ShapePath {
        width: 400,
        height: 300,
        commands,
    }
}

fn refused(path: ShapePath) -> bool {
    deck(path).validate() == Err(ModelValidationError::PathOutOfRange { slide: 0 })
}

#[test]
fn a_path_is_written_as_custom_geometry() {
    let xml = slide_xml(&deck(sample()));
    assert!(xml.contains("<a:custGeom>"));
    assert!(xml.contains("<a:path w=\"400\" h=\"300\">"));
    assert!(xml.contains("<a:moveTo><a:pt x=\"0\" y=\"0\"/></a:moveTo>"));
    assert!(xml.contains("<a:lnTo><a:pt x=\"400\" y=\"0\"/></a:lnTo>"));
    assert!(xml.contains(
        "<a:cubicBezTo><a:pt x=\"400\" y=\"100\"/><a:pt x=\"300\" y=\"300\"/><a:pt x=\"200\" y=\"300\"/></a:cubicBezTo>"
    ));
    assert!(xml.contains("<a:close/>"));
    assert!(!xml.contains("<a:prstGeom"));
}

#[test]
fn a_written_path_reads_back_unchanged() {
    let (_directory, path, _bytes) = written(&deck(sample()));
    let back = read(&path);
    assert_eq!(only_shape(&back).geometry, ShapeGeometry::Path(sample()));
}

#[test]
fn the_command_count_is_bounded_at_n_n_plus_one_and_8n() {
    assert!(deck(lines(MAX_PATH_COMMANDS)).validate().is_ok());
    assert!(refused(lines(MAX_PATH_COMMANDS + 1)));
    assert!(refused(lines(8 * MAX_PATH_COMMANDS)));
}

#[test]
fn the_point_count_is_bounded_at_n_n_plus_one_and_8n() {
    let with_points = |points: usize| {
        let mut path = lines(1);
        let cubics = (points - 1) / 3;
        path.commands
            .extend((0..cubics).map(|_| PathCommand::Cubic(point(1, 1), point(2, 2), point(3, 3))));
        path.commands
            .extend((0..(points - 1) % 3).map(|_| PathCommand::Line(point(4, 4))));
        path
    };
    assert!(deck(with_points(MAX_PATH_POINTS)).validate().is_ok());
    assert!(refused(with_points(MAX_PATH_POINTS + 1)));
    assert!(refused(with_points(8 * MAX_PATH_POINTS)));
}

#[test]
fn the_extent_and_coordinates_are_bounded() {
    let sized = |width: u32, height: u32| ShapePath {
        width,
        height,
        ..sample()
    };
    assert!(deck(sized(MAX_PATH_EXTENT, MAX_PATH_EXTENT))
        .validate()
        .is_ok());
    for (width, height) in [
        (MAX_PATH_EXTENT + 1, 1),
        (1, MAX_PATH_EXTENT + 1),
        (8 * MAX_PATH_EXTENT, 1),
        (0, 1),
        (1, 0),
    ] {
        assert!(refused(sized(width, height)), "{width} {height}");
    }
    let at = |x: i32| ShapePath {
        commands: vec![PathCommand::Move(point(x, 0)), PathCommand::Close],
        ..sample()
    };
    let limit = MAX_PATH_COORDINATE as i32;
    assert!(deck(at(limit)).validate().is_ok());
    assert!(deck(at(-limit)).validate().is_ok());
    assert!(refused(at(limit + 1)));
    assert!(refused(at(i32::MIN)));
}

#[test]
fn a_path_must_start_with_a_move_and_draw_only_inside_an_open_subpath() {
    let with = |commands: Vec<PathCommand>| ShapePath {
        commands,
        ..sample()
    };
    assert!(refused(with(vec![])));
    assert!(refused(with(vec![PathCommand::Close])));
    assert!(refused(with(vec![PathCommand::Line(point(1, 1))])));
    assert!(refused(with(vec![
        PathCommand::Move(point(0, 0)),
        PathCommand::Close,
        PathCommand::Line(point(1, 1)),
    ])));
    assert!(deck(with(vec![
        PathCommand::Move(point(0, 0)),
        PathCommand::Close,
        PathCommand::Move(point(1, 1)),
    ]))
    .validate()
    .is_ok());
}
