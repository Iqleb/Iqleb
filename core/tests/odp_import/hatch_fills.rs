use super::support::*;
use iqleb_core::rich_content::{
    HatchFill, Presentation, RgbColor, ShapeFill, MAX_HATCH_SPACING_EMU, MIN_HATCH_SPACING_EMU,
};
use iqleb_core::slide_render::Op;

const HATCH: &str = "<draw:hatch draw:name=\"H\" draw:style=\"double\" draw:color=\"#ff0000\" draw:distance=\"0.2cm\" draw:rotation=\"450\"/>";

const PLAIN: &str = "draw:fill=\"hatch\" draw:fill-hatch-name=\"H\"";
const SIZE: &str = "svg:width=\"4cm\" svg:height=\"3cm\"";

fn read_hatched(hatch: &str, graphic: &str, size: &str) -> Presentation {
    let styles = super::support::styles(hatch, "", MASTER);
    let automatic = format!(
        "<style:style style:name=\"gr1\" style:family=\"graphic\"><style:graphic-properties {graphic}/></style:style>"
    );
    let shape = format!(
        "<draw:custom-shape draw:style-name=\"gr1\" svg:x=\"0cm\" svg:y=\"0cm\" {size}><draw:enhanced-geometry draw:type=\"rectangle\"/></draw:custom-shape>"
    );
    Odp::new(&automatic, &page("A", &shape))
        .with_styles(styles)
        .read()
        .expect("read odp")
}

fn hatch_lines(deck: &Presentation) -> usize {
    let scene = scene_of(deck);
    scene.pages[0]
        .ops
        .iter()
        .map(|op| match op {
            Op::Hatch(hatch) => hatch.lines.len() / 2,
            _ => 0,
        })
        .sum()
}

#[test]
fn a_hatch_fill_is_modelled() {
    let deck = read_hatched(
        HATCH,
        "draw:fill=\"hatch\" draw:fill-hatch-name=\"H\" draw:fill-hatch-solid=\"true\" draw:fill-color=\"#00ff00\"",
        SIZE,
    );
    assert_eq!(
        fill_of(&deck),
        ShapeFill::Hatch(HatchFill {
            color: RgbColor {
                red: 255,
                green: 0,
                blue: 0
            },
            background: Some(RgbColor {
                red: 0,
                green: 255,
                blue: 0
            }),
            angle_tenths: 450,
            spacing_emu: 72_000,
            crossed: true,
        })
    );
    deck.validate().unwrap();
}

#[test]
fn a_hatch_without_a_background_or_a_definition_is_handled() {
    let transparent = read_hatched(
        HATCH,
        "draw:fill=\"hatch\" draw:fill-hatch-name=\"H\" draw:fill-color=\"#00ff00\"",
        SIZE,
    );
    let ShapeFill::Hatch(hatch) = fill_of(&transparent) else {
        panic!("expected hatch")
    };
    assert_eq!(hatch.background, None);
    let missing = read_hatched("", PLAIN, SIZE);
    assert_eq!(
        fill_of(&missing),
        ShapeFill::Unsupported("hatch".to_owned())
    );
}

#[test]
fn hatch_spacing_is_clamped_into_the_model_range() {
    let tight = HATCH.replace("0.2cm", "0.001cm");
    let wide = HATCH.replace("0.2cm", "100cm");
    for (definition, expected) in [
        (tight, MIN_HATCH_SPACING_EMU),
        (wide, MAX_HATCH_SPACING_EMU),
    ] {
        let deck = read_hatched(&definition, PLAIN, SIZE);
        let ShapeFill::Hatch(hatch) = fill_of(&deck) else {
            panic!("expected hatch")
        };
        assert_eq!(hatch.spacing_emu, expected);
    }
}

#[test]
fn a_hatch_renders_clipped_lines() {
    let deck = read_hatched(HATCH, PLAIN, SIZE);
    assert!(hatch_lines(&deck) > 2);
}

#[test]
fn the_hatch_line_count_stops_at_the_cap_for_n_n_plus_one_and_8n() {
    let single = HATCH.replace("double", "single").replace("0.2cm", "1pt");
    let side = |diagonal: f64| format!("{:.2}pt", diagonal / 2f64.sqrt());
    for diagonal in [512.0, 514.0, 4_096.0] {
        let size = format!("svg:width=\"{0}\" svg:height=\"{0}\"", side(diagonal));
        let deck = read_hatched(&single, PLAIN, &size);
        assert!(hatch_lines(&deck) <= 513, "{diagonal}");
    }
}

#[test]
fn a_half_turn_hatch_angle_wraps_to_zero_and_a_crossed_hatch_has_two_directions() {
    let wrapped = read_hatched(&HATCH.replace("450", "2250"), PLAIN, SIZE);
    let ShapeFill::Hatch(hatch) = fill_of(&wrapped) else {
        panic!("expected hatch")
    };
    assert_eq!(hatch.angle_tenths, 450);
    let flat = read_hatched(&HATCH.replace("450", "1800"), PLAIN, SIZE);
    let ShapeFill::Hatch(hatch) = fill_of(&flat) else {
        panic!("expected hatch")
    };
    assert_eq!(hatch.angle_tenths, 0);
    let scene = scene_of(&flat);
    let lines: Vec<_> = scene.pages[0]
        .ops
        .iter()
        .filter_map(|op| match op {
            Op::Hatch(hatch) => Some(hatch.lines.clone()),
            _ => None,
        })
        .flatten()
        .collect();
    let points: Vec<(f32, f32)> = lines
        .iter()
        .map(|segment| match *segment {
            iqleb_core::slide_render::Segment::Move(x, y)
            | iqleb_core::slide_render::Segment::Line(x, y) => (x, y),
            _ => (0.0, 0.0),
        })
        .collect();
    let horizontal = points
        .chunks(2)
        .any(|pair| (pair[0].1 - pair[1].1).abs() < 0.01);
    let vertical = points
        .chunks(2)
        .any(|pair| (pair[0].0 - pair[1].0).abs() < 0.01);
    assert!(horizontal && vertical);
}
