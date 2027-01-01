use iqleb_core::rich_content::Presentation;
use iqleb_core::slide_render::{Op, Scene};

use super::support::{deck_with_slide, paragraph_xml, read_parts, scene_of, text_shape};

const FRAME: (f32, f32, f32, f32) = (100.0, 50.0, 500.0, 300.0);
const INSET: f32 = 7.2;

fn read_tabs(properties: &str, text: &str) -> Presentation {
    let paragraph = paragraph_xml(properties, text);
    read_parts(&deck_with_slide("", &text_shape(10, FRAME, "", &paragraph)))
}

fn drawn_columns(scene: &Scene<'_>) -> Vec<f32> {
    scene.pages[0]
        .ops
        .iter()
        .filter_map(|op| match op {
            Op::Text(text) => Some(text.matrix.e - FRAME.0 - INSET),
            _ => None,
        })
        .collect()
}

fn columns(properties: &str, text: &str) -> Vec<f32> {
    drawn_columns(&scene_of(&read_tabs(properties, text)))
}

#[test]
fn a_custom_tab_stop_replaces_the_default_inch() {
    let drawn = columns(
        r#"><a:tabLst><a:tab pos="2540000" algn="l"/></a:tabLst>"#,
        "A\tB",
    );
    assert_eq!(drawn.len(), 2);
    assert!((drawn[1] - 200.0).abs() < 0.01, "{drawn:?}");
}

#[test]
fn each_tab_takes_the_next_stop() {
    let drawn = columns(
        r#"><a:tabLst><a:tab pos="1270000" algn="l"/><a:tab pos="3810000" algn="l"/></a:tabLst>"#,
        "A\tB\tC",
    );
    assert_eq!(drawn.len(), 3);
    assert!((drawn[1] - 100.0).abs() < 0.01, "{drawn:?}");
    assert!((drawn[2] - 300.0).abs() < 0.01, "{drawn:?}");
}

#[test]
fn past_the_last_stop_tabs_fall_back_to_the_inch_grid() {
    let drawn = columns(
        r#"><a:tabLst><a:tab pos="1270000" algn="l"/></a:tabLst>"#,
        "A\tB\tC",
    );
    assert!((drawn[1] - 100.0).abs() < 0.01, "{drawn:?}");
    assert!((drawn[2] - 144.0).abs() < 0.01, "{drawn:?}");
}

#[test]
fn a_tab_stop_that_is_not_left_aligned_is_drawn_left_and_reported() {
    let presentation = read_tabs(
        r#"><a:tabLst><a:tab pos="2540000" algn="r"/></a:tabLst>"#,
        "A\tB",
    );
    let scene = scene_of(&presentation);
    assert_eq!(
        scene.report.downgrades.get("non-left tab stop"),
        Some(&vec![1])
    );
    let drawn = drawn_columns(&scene);
    assert!((drawn[1] - 200.0).abs() < 0.01, "{drawn:?}");
}
