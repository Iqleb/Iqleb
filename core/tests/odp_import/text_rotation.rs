use super::support::*;
use iqleb_core::rich_content::{ObjectContent, Presentation, FULL_TURN_60000THS};
use iqleb_core::slide_render::Op;

fn shape_with(graphic: &str, geometry: &str) -> Presentation {
    let automatic = format!(
        "<style:style style:name=\"gr1\" style:family=\"graphic\"><style:graphic-properties {graphic}/></style:style>"
    );
    let shape = format!(
        "<draw:custom-shape draw:style-name=\"gr1\" svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"8cm\" svg:height=\"2cm\"><draw:enhanced-geometry draw:type=\"rectangle\" {geometry}/><text:p>label</text:p></draw:custom-shape>"
    );
    Odp::new(&automatic, &page("A", &shape))
        .read()
        .expect("read odp")
}

fn rotation(deck: &Presentation) -> u32 {
    match &objects(deck, 0)[0].content {
        ObjectContent::Shape(shape) => shape.text.as_ref().expect("text").rotation_60000ths,
        other => panic!("not a shape: {other:?}"),
    }
}

fn turn(degrees: u32) -> u32 {
    degrees * 60_000
}

#[test]
fn the_text_area_rotation_angle_turns_the_text_counter_clockwise() {
    assert_eq!(
        rotation(&shape_with("style:rotation-angle=\"90\"", "")),
        turn(270)
    );
    assert_eq!(
        rotation(&shape_with("", "draw:text-rotate-angle=\"45\"")),
        turn(315)
    );
    assert_eq!(rotation(&shape_with("", "")), 0);
}

#[test]
fn the_geometry_angle_wins_over_the_style_angle() {
    let deck = shape_with(
        "style:rotation-angle=\"90\"",
        "draw:text-rotate-angle=\"180\"",
    );
    assert_eq!(rotation(&deck), turn(180));
}

#[test]
fn angles_wrap_into_one_turn_at_n_n_plus_one_and_8n() {
    for (angle, expected) in [
        ("359", 1),
        ("360", 0),
        ("361", 359),
        ("2880", 0),
        ("-45", 45),
    ] {
        let deck = shape_with(&format!("style:rotation-angle=\"{angle}\""), "");
        assert_eq!(rotation(&deck), turn(expected), "{angle}");
        assert!(rotation(&deck) < FULL_TURN_60000THS);
        deck.validate().unwrap();
    }
}

#[test]
fn the_rendered_text_is_turned() {
    let matrix_b = |graphic: &str| {
        let deck = shape_with(graphic, "");
        let scene = scene_of(&deck);
        scene.pages[0]
            .ops
            .iter()
            .find_map(|op| match op {
                Op::Text(text) => Some(text.matrix.b),
                _ => None,
            })
            .expect("text")
    };
    assert!(matrix_b("").abs() < 1e-3);
    assert!(matrix_b("style:rotation-angle=\"90\"").abs() > 0.9);
}
