use iqleb_core::rich_content::{
    ObjectContent, PathCommand, PathPoint, Presentation, ShapeGeometry, MAX_PATH_COMMANDS,
    MAX_PATH_POINTS,
};

use super::support::{deck_with_slide, objects, read_parts};

fn point(x: i32, y: i32) -> PathPoint {
    PathPoint { x, y }
}

fn shape(geometry: &str) -> String {
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="10" name="Free"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1000000" cy="500000"/></a:xfrm>{geometry}<a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></p:spPr></p:sp>"#
    )
}

fn custom(path_attributes: &str, body: &str) -> Presentation {
    read_parts(&deck_with_slide(
        "",
        &shape(&format!(
            "<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l=\"0\" t=\"0\" r=\"r\" b=\"b\"/><a:pathLst><a:path {path_attributes}>{body}</a:path></a:pathLst></a:custGeom>"
        )),
    ))
}

fn geometry_of(deck: &Presentation) -> ShapeGeometry {
    match &objects(deck, 0)[0].content {
        ObjectContent::Shape(shape) => shape.geometry.clone(),
        other => panic!("not a shape: {other:?}"),
    }
}

fn commands_of(deck: &Presentation) -> Vec<PathCommand> {
    match geometry_of(deck) {
        ShapeGeometry::Path(path) => path.commands,
        other => panic!("not a path: {other:?}"),
    }
}

fn pt(x: i32, y: i32) -> String {
    format!("<a:pt x=\"{x}\" y=\"{y}\"/>")
}

fn lines(count: usize) -> String {
    let mut body = format!("<a:moveTo>{}</a:moveTo>", pt(0, 0));
    for index in 1..count {
        body.push_str(&format!("<a:lnTo>{}</a:lnTo>", pt(index as i32 % 400, 1)));
    }
    body
}

fn is_unsupported(deck: &Presentation) -> bool {
    matches!(geometry_of(deck), ShapeGeometry::Unsupported(_))
}

#[test]
fn move_line_cubic_and_close_are_read() {
    let body = format!(
        "<a:moveTo>{}</a:moveTo><a:lnTo>{}</a:lnTo><a:cubicBezTo>{}{}{}</a:cubicBezTo><a:close/>",
        pt(0, 0),
        pt(400, 0),
        pt(400, 100),
        pt(300, 300),
        pt(200, 300),
    );
    let deck = custom("w=\"400\" h=\"300\"", &body);
    assert_eq!(
        commands_of(&deck),
        vec![
            PathCommand::Move(point(0, 0)),
            PathCommand::Line(point(400, 0)),
            PathCommand::Cubic(point(400, 100), point(300, 300), point(200, 300)),
            PathCommand::Close,
        ]
    );
    match geometry_of(&deck) {
        ShapeGeometry::Path(path) => assert_eq!((path.width, path.height), (400, 300)),
        other => panic!("{other:?}"),
    }
    deck.validate().unwrap();
}

#[test]
fn a_quadratic_curve_is_raised_to_a_cubic() {
    let body = format!(
        "<a:moveTo>{}</a:moveTo><a:quadBezTo>{}{}</a:quadBezTo>",
        pt(0, 0),
        pt(300, 0),
        pt(300, 300),
    );
    let deck = custom("w=\"400\" h=\"300\"", &body);
    assert_eq!(
        commands_of(&deck),
        vec![
            PathCommand::Move(point(0, 0)),
            PathCommand::Cubic(point(200, 0), point(300, 100), point(300, 300)),
        ]
    );
}

#[test]
fn what_the_path_model_cannot_hold_stays_unsupported() {
    let arc = format!(
        "<a:moveTo>{}</a:moveTo><a:arcTo wR=\"10\" hR=\"10\" stAng=\"0\" swAng=\"5400000\"/>",
        pt(0, 0)
    );
    let start = format!("<a:lnTo>{}</a:lnTo>", pt(1, 1));
    let line = format!("<a:moveTo>{0}</a:moveTo><a:lnTo>{0}</a:lnTo>", pt(1, 1));
    for deck in [
        custom("w=\"400\" h=\"300\"", &arc),
        custom("w=\"400\" h=\"300\"", &start),
        custom("w=\"400\" h=\"300\"", ""),
        custom("", &line),
        custom("w=\"0\" h=\"300\"", &line),
        custom("w=\"400\" h=\"-3\"", &line),
        custom(
            "w=\"400\" h=\"300\"",
            "<a:moveTo><a:pt x=\"a\" y=\"1\"/></a:moveTo>",
        ),
    ] {
        assert!(is_unsupported(&deck), "{:?}", geometry_of(&deck));
    }
}

#[test]
fn the_command_count_stops_at_the_limit_for_n_n_plus_one_and_8n() {
    let commands = MAX_PATH_COMMANDS;
    assert_eq!(
        commands_of(&custom("w=\"400\" h=\"300\"", &lines(commands))).len(),
        commands
    );
    for count in [commands + 1, 8 * commands] {
        assert!(
            is_unsupported(&custom("w=\"400\" h=\"300\"", &lines(count))),
            "{count}"
        );
    }
}

#[test]
fn the_point_count_stops_at_the_limit_for_n_n_plus_one_and_8n() {
    let cubic = format!(
        "<a:cubicBezTo>{}{}{}</a:cubicBezTo>",
        pt(1, 1),
        pt(2, 2),
        pt(3, 3)
    );
    let with = |cubics: usize| {
        custom(
            "w=\"400\" h=\"300\"",
            &format!("<a:moveTo>{}</a:moveTo>{}", pt(0, 0), cubic.repeat(cubics)),
        )
    };
    let fit = (MAX_PATH_POINTS - 1) / 3;
    assert_eq!(commands_of(&with(fit)).len(), fit + 1);
    for count in [fit + 1, 8 * fit] {
        assert!(is_unsupported(&with(count)), "{count}");
    }
}

#[test]
fn only_the_first_path_is_read() {
    let deck = read_parts(&deck_with_slide(
        "",
        &shape(&format!(
            "<a:custGeom><a:pathLst><a:path w=\"4\" h=\"4\"><a:moveTo>{0}</a:moveTo><a:lnTo>{1}</a:lnTo></a:path><a:path w=\"9\" h=\"9\"><a:moveTo>{0}</a:moveTo><a:lnTo>{1}</a:lnTo></a:path></a:pathLst></a:custGeom>",
            pt(0, 0),
            pt(4, 4)
        )),
    ));
    match geometry_of(&deck) {
        ShapeGeometry::Path(path) => assert_eq!((path.width, path.commands.len()), (4, 2)),
        other => panic!("{other:?}"),
    }
}
