use super::support::*;
use iqleb_core::rich_content::{
    GradientShape, ObjectContent, PresetGeometry, ShapeFill, ShapeGeometry, TextAnchor,
};

fn shape(
    object: &iqleb_core::rich_content::SlideObject,
) -> &iqleb_core::rich_content::ShapeContent {
    match &object.content {
        ObjectContent::Shape(shape) => shape,
        other => panic!("not a shape: {other:?}"),
    }
}

fn custom(kind: &str, extra: &str) -> String {
    format!("<draw:custom-shape svg:x=\"1cm\" svg:y=\"2cm\" svg:width=\"4cm\" svg:height=\"3cm\" {extra}><draw:enhanced-geometry draw:type=\"{kind}\"/><text:p>label</text:p></draw:custom-shape>")
}

#[test]
fn custom_shapes_map_the_preset_subset_and_keep_text() {
    let deck = read_pages(&page(
        "A",
        &(custom("ellipse", "") + &custom("ooxml-roundRect", "") + &custom("mso-spt99", "")),
    ));
    let objects = objects(&deck, 0);
    assert_eq!(
        shape(objects[0]).geometry,
        ShapeGeometry::Preset(PresetGeometry::Ellipse)
    );
    assert_eq!(
        shape(objects[1]).geometry,
        ShapeGeometry::Preset(PresetGeometry::RoundedRectangle)
    );
    assert!(matches!(
        shape(objects[2]).geometry,
        ShapeGeometry::Unsupported(_)
    ));
    assert_eq!(text_of(shape_text(objects[0])[0]), "label");
    assert!(constructs(&deck).contains(&"preset geometry"));
}

#[test]
fn fill_stroke_and_text_anchor_come_from_the_graphic_style() {
    let automatic = "<style:style style:name=\"gr1\" style:family=\"graphic\"><style:graphic-properties draw:fill=\"solid\" draw:fill-color=\"#00ff00\" draw:stroke=\"solid\" svg:stroke-color=\"#0000ff\" svg:stroke-width=\"0.1cm\" draw:textarea-vertical-align=\"middle\" fo:padding-left=\"0.2cm\"/></style:style>";
    let deck = read_with(
        automatic,
        &page("A", &custom("rectangle", "draw:style-name=\"gr1\"")),
    );
    let shape = shape(objects(&deck, 0)[0]);
    assert!(matches!(shape.fill, ShapeFill::Solid(color) if color.green == 255));
    let stroke = shape.stroke.expect("stroke");
    assert_eq!(stroke.width_emu, Some(36_000));
    assert_eq!(stroke.color.unwrap().blue, 255);
    let body = shape.text.as_ref().unwrap();
    assert_eq!(body.anchor, Some(TextAnchor::Middle));
    assert_eq!(body.insets.left_emu, Some(72_000));
}

#[test]
fn gradient_fills_are_modelled() {
    let styles = super::support::styles(
        "<draw:gradient draw:name=\"G\" draw:style=\"linear\" draw:start-color=\"#ff0000\" draw:end-color=\"#0000ff\" draw:angle=\"0\"/>",
        "",
        MASTER,
    );
    let automatic = "<style:style style:name=\"gr1\" style:family=\"graphic\"><style:graphic-properties draw:fill=\"gradient\" draw:fill-gradient-name=\"G\"/></style:style>";
    let deck = Odp::new(
        automatic,
        &page("A", &custom("rectangle", "draw:style-name=\"gr1\"")),
    )
    .with_styles(styles)
    .read()
    .unwrap();
    let ShapeFill::Gradient(gradient) = &shape(objects(&deck, 0)[0]).fill else {
        panic!("expected gradient")
    };
    assert_eq!(gradient.stops.len(), 2);
    assert!(matches!(gradient.shape, GradientShape::Linear { .. }));
    deck.validate().unwrap();
}

#[test]
fn rectangles_ellipses_and_lines() {
    let slide = "<draw:rect svg:x=\"0cm\" svg:y=\"0cm\" svg:width=\"2cm\" svg:height=\"1cm\" draw:corner-radius=\"0.2cm\"/>\
<draw:ellipse svg:x=\"0cm\" svg:y=\"0cm\" svg:width=\"2cm\" svg:height=\"1cm\"/>\
<draw:line svg:x1=\"5cm\" svg:y1=\"4cm\" svg:x2=\"1cm\" svg:y2=\"1cm\"/>";
    let deck = read_pages(&page("A", slide));
    let objects = objects(&deck, 0);
    assert_eq!(
        shape(objects[0]).geometry,
        ShapeGeometry::Preset(PresetGeometry::RoundedRectangle)
    );
    assert_eq!(
        shape(objects[1]).geometry,
        ShapeGeometry::Preset(PresetGeometry::Ellipse)
    );
    assert_eq!(shape(objects[2]).geometry, ShapeGeometry::Line);
    let frame = objects[2].frame;
    let bounds = frame.bounds.unwrap();
    assert_eq!(
        (bounds.x_emu, bounds.width_emu, bounds.height_emu),
        (360_000, 1_440_000, 1_080_000)
    );
    assert!(frame.flip_horizontal && frame.flip_vertical);
}

#[test]
fn a_turn_is_about_the_page_origin_and_comes_before_the_move() {
    let slide = "<draw:custom-shape draw:transform=\"rotate (1.5707963267949) translate (2cm 1cm)\" svg:width=\"4cm\" svg:height=\"2cm\"><draw:enhanced-geometry draw:type=\"rectangle\"/></draw:custom-shape>";
    let deck = read_pages(&page("A", slide));
    let frame = objects(&deck, 0)[0].frame;
    assert_eq!(frame.rotation_60000ths, 270 * 60_000);
    let bounds = frame.bounds.unwrap();
    assert_eq!((bounds.width_emu, bounds.height_emu), (1_440_000, 720_000));
    assert_eq!((bounds.x_emu, bounds.y_emu), (360_000, -720_000));
}

#[test]
fn a_turned_shape_has_the_position_libreoffice_exports_for_it() {
    for (transform, width, height, degrees, x, y) in [
        (
            "rotate (-0.261799387799149) translate (2.999cm 1.597cm)",
            "7.619cm",
            "2.539cm",
            15,
            914_400,
            914_040,
        ),
        (
            "rotate (-1.5707963267949) translate (16.51cm 1.27cm)",
            "5.079cm",
            "2.539cm",
            90,
            4_572_360,
            914_400,
        ),
        (
            "rotate (2.79252680319093) translate (7.032cm 12.222cm)",
            "5.079cm",
            "2.539cm",
            200,
            914_400,
            3_200_760,
        ),
        (
            "rotate (0.523598775598299) translate (12.405cm 10.33cm)",
            "5.079cm",
            "2.539cm",
            330,
            4_571_640,
            3_200_400,
        ),
    ] {
        let slide = format!("<draw:rect draw:transform=\"{transform}\" svg:width=\"{width}\" svg:height=\"{height}\"/>");
        let deck = read_pages(&page("A", &slide));
        let frame = objects(&deck, 0)[0].frame;
        let bounds = frame.bounds.unwrap();
        assert_eq!((frame.rotation_60000ths + 30_000) / 60_000, degrees);
        assert!(
            (bounds.x_emu - x).abs() <= 720 && (bounds.y_emu - y).abs() <= 720,
            "{transform}: {bounds:?}"
        );
    }
}

#[test]
fn groups_nest_children_and_span_their_bounds() {
    let slide = "<draw:g><draw:rect svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"2cm\" svg:height=\"2cm\"/><draw:rect svg:x=\"4cm\" svg:y=\"2cm\" svg:width=\"2cm\" svg:height=\"2cm\"/></draw:g>";
    let deck = read_pages(&page("A", slide));
    let group = objects(&deck, 0)[0];
    let ObjectContent::Group(children) = &group.content else {
        panic!("expected group")
    };
    assert_eq!(children.len(), 2);
    let bounds = group.frame.bounds.unwrap();
    assert_eq!(
        (
            bounds.x_emu,
            bounds.y_emu,
            bounds.width_emu,
            bounds.height_emu
        ),
        (360_000, 360_000, 1_800_000, 1_080_000)
    );
}

fn gradient_stops(definition: &str) -> Vec<(u32, (u8, u8, u8))> {
    let styles = super::support::styles(definition, "", MASTER);
    let automatic = "<style:style style:name=\"gr1\" style:family=\"graphic\"><style:graphic-properties draw:fill=\"gradient\" draw:fill-gradient-name=\"G\"/></style:style>";
    let deck = Odp::new(
        automatic,
        &page("A", &custom("rectangle", "draw:style-name=\"gr1\"")),
    )
    .with_styles(styles)
    .read()
    .unwrap();
    deck.validate().unwrap();
    let ShapeFill::Gradient(gradient) = &shape(objects(&deck, 0)[0]).fill else {
        panic!("expected gradient")
    };
    gradient
        .stops
        .iter()
        .map(|stop| {
            (
                stop.position_thousandths,
                (stop.color.red, stop.color.green, stop.color.blue),
            )
        })
        .collect()
}

#[test]
fn gradient_intensity_darkens_the_stop_colours() {
    let stops = gradient_stops(
        "<draw:gradient draw:name=\"G\" draw:style=\"linear\" draw:start-color=\"#ff8000\" draw:end-color=\"#0000ff\" draw:start-intensity=\"50%\" draw:end-intensity=\"100%\"/>",
    );
    assert_eq!(stops, [(0, (128, 64, 0)), (100_000, (0, 0, 255))]);
}

#[test]
fn gradient_border_holds_the_start_colour_for_that_share() {
    let linear = gradient_stops(
        "<draw:gradient draw:name=\"G\" draw:style=\"linear\" draw:start-color=\"#ff0000\" draw:end-color=\"#0000ff\" draw:border=\"20%\"/>",
    );
    assert_eq!(
        linear,
        [
            (0, (255, 0, 0)),
            (20_000, (255, 0, 0)),
            (100_000, (0, 0, 255))
        ]
    );
    let radial = gradient_stops(
        "<draw:gradient draw:name=\"G\" draw:style=\"radial\" draw:start-color=\"#ff0000\" draw:end-color=\"#0000ff\" draw:border=\"30%\"/>",
    );
    assert_eq!(
        radial,
        [
            (0, (0, 0, 255)),
            (70_000, (255, 0, 0)),
            (100_000, (255, 0, 0))
        ]
    );
    let axial = gradient_stops(
        "<draw:gradient draw:name=\"G\" draw:style=\"axial\" draw:start-color=\"#ff0000\" draw:end-color=\"#0000ff\" draw:border=\"20%\"/>",
    );
    assert_eq!(axial.len(), 5);
    assert_eq!(axial[1].0, 10_000);
    assert_eq!(axial[3].0, 90_000);
}

#[test]
fn gradient_intensity_and_border_outside_their_range_are_clamped() {
    let stops = gradient_stops(
        "<draw:gradient draw:name=\"G\" draw:style=\"linear\" draw:start-color=\"#ff0000\" draw:end-color=\"#0000ff\" draw:start-intensity=\"400%\" draw:border=\"900%\"/>",
    );
    assert_eq!(stops[0], (0, (255, 0, 0)));
    assert_eq!(stops[1], (100_000, (255, 0, 0)));
    assert_eq!(stops.last().unwrap().0, 100_000);
}
