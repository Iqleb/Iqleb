use iqleb_core::slide_render::Op;

use super::support::{deck_with_slide, read_parts, scene_of, text_shape};

const FRAME: (f32, f32, f32, f32) = (100.0, 50.0, 400.0, 300.0);

fn runs(first: &str, second: &str) -> Vec<(f32, f32)> {
    let paragraph = format!(
        r#"<a:p><a:r><a:rPr lang="en-US" sz="2000" {first}/><a:t>Base</a:t></a:r><a:r><a:rPr lang="en-US" sz="2000" {second}/><a:t>Up</a:t></a:r></a:p>"#
    );
    let deck = deck_with_slide("", &text_shape(10, FRAME, "", &paragraph));
    let presentation = read_parts(&deck);
    scene_of(&presentation).pages[0]
        .ops
        .iter()
        .filter_map(|op| match op {
            Op::Text(text) => Some((text.size, text.matrix.f)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_superscript_run_is_smaller_and_raised() {
    let drawn = runs("", r#"baseline="30000""#);
    assert_eq!(drawn.len(), 2);
    assert!(drawn[1].0 < drawn[0].0, "{drawn:?}");
    assert!(drawn[1].1 < drawn[0].1 - 3.0, "{drawn:?}");
}

#[test]
fn a_subscript_run_is_smaller_and_lowered() {
    let drawn = runs("", r#"baseline="-25000""#);
    assert!(drawn[1].0 < drawn[0].0, "{drawn:?}");
    assert!(drawn[1].1 > drawn[0].1 + 2.0, "{drawn:?}");
}

#[test]
fn a_zero_baseline_changes_nothing() {
    let drawn = runs("", r#"baseline="0""#);
    assert_eq!(drawn[0], drawn[1]);
}
