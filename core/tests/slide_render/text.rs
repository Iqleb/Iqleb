use iqleb_core::rich_content::{AutoFit, ParagraphAlignment};
use iqleb_core::slide_render::{Op, TextOp};

use super::support::*;

const BOX_LEFT: f32 = 50.0;
const BOX_WIDTH: f32 = 300.0;
const INSET: f32 = 7.2;

fn baselines(ops: &[&TextOp]) -> Vec<f32> {
    let mut lines: Vec<f32> = ops
        .iter()
        .map(|op| (op.matrix.f * 100.0).round() / 100.0)
        .collect();
    lines.dedup();
    lines
}

fn boxed(
    paragraphs: Vec<iqleb_core::rich_content::SlideParagraph>,
) -> iqleb_core::rich_content::Presentation {
    one_slide(vec![text_box(
        bounds(BOX_LEFT, 40.0, BOX_WIDTH, 200.0),
        paragraphs,
    )])
}

#[test]
fn text_starts_inside_the_inset_with_the_authored_size() {
    let presentation = boxed(vec![plain("Hello")]);
    let scene = scene(&presentation);
    let ops = text_ops(&scene, 0);
    assert_eq!(ops.len(), 1);
    assert_eq!(ops[0].size, 18.0);
    assert!((ops[0].matrix.e - (BOX_LEFT + INSET)).abs() < 0.01);
    assert!(ops[0].matrix.f > 40.0 + 3.6);
}

#[test]
fn a_long_sentence_wraps_into_lines_that_fit_the_box() {
    let sentence = "The quick brown fox jumps over the lazy dog and keeps running across the field until the box is full. ".repeat(3);
    let presentation = boxed(vec![plain(sentence.trim())]);
    let scene = scene(&presentation);
    let ops = text_ops(&scene, 0);
    let lines = baselines(&ops);
    assert!(lines.len() >= 4, "{} lines", lines.len());
    let gaps: Vec<f32> = lines.windows(2).map(|pair| pair[1] - pair[0]).collect();
    assert!(
        gaps.iter().all(|gap| (gap - gaps[0]).abs() < 0.05),
        "{gaps:?}"
    );
    assert!((18.0..32.0).contains(&gaps[0]), "line height {}", gaps[0]);
    for op in &ops {
        let last = op.glyphs.last().expect("a glyph");
        assert!(
            op.matrix.e + last.x < BOX_LEFT + BOX_WIDTH,
            "a line passes the box"
        );
    }
    assert_eq!(
        drawn_text(&scene, 0).replace(' ', ""),
        sentence.trim().replace(' ', "")
    );
}

#[test]
fn a_word_wider_than_the_box_breaks_at_a_character_boundary() {
    let word = "W".repeat(60);
    let presentation = boxed(vec![plain(&word)]);
    let scene = scene(&presentation);
    let ops = text_ops(&scene, 0);
    assert!(baselines(&ops).len() >= 3);
    assert_eq!(drawn_text(&scene, 0), word);
}

#[test]
fn alignment_moves_a_line_between_the_edges_of_the_box() {
    let origin = |alignment| {
        let presentation = boxed(vec![aligned(plain("Edge"), alignment)]);
        let scene = scene(&presentation);
        text_ops(&scene, 0)[0].matrix.e
    };
    let (start, centre, end) = (
        origin(ParagraphAlignment::Start),
        origin(ParagraphAlignment::Center),
        origin(ParagraphAlignment::End),
    );
    assert!(start < centre && centre < end, "{start} {centre} {end}");
    assert!((start - (BOX_LEFT + INSET)).abs() < 0.01);
    let middle = BOX_LEFT + BOX_WIDTH / 2.0;
    assert!(centre < middle && middle - centre < 30.0);
    assert!(end > BOX_LEFT + BOX_WIDTH - INSET - 60.0);
}

#[test]
fn a_right_to_left_paragraph_starts_at_the_right_edge() {
    let presentation = boxed(vec![right_to_left(plain("مرحبا بالعالم"))]);
    let scene = scene(&presentation);
    let ops = text_ops(&scene, 0);
    assert!(ops.iter().all(|op| op.rtl));
    let left = ops.iter().map(|op| op.matrix.e).fold(f32::MAX, f32::min);
    assert!(left > BOX_LEFT + BOX_WIDTH / 2.0, "{left}");
}

#[test]
fn hebrew_and_latin_keep_logical_text_in_a_right_to_left_paragraph() {
    let presentation = boxed(vec![right_to_left(plain("שלום Iqleb 2026"))]);
    let scene = scene(&presentation);
    let sources: Vec<&str> = text_ops(&scene, 0)
        .iter()
        .map(|op| op.source.as_str())
        .collect();
    assert!(
        sources.iter().any(|source| source.contains("שלום")),
        "{sources:?}"
    );
    assert!(
        sources.iter().any(|source| source.contains("Iqleb")),
        "{sources:?}"
    );
    let mut drawn: Vec<char> = sources.concat().chars().collect();
    let mut typed: Vec<char> = "שלום Iqleb 2026".chars().collect();
    drawn.sort_unstable();
    typed.sort_unstable();
    assert_eq!(drawn, typed);
}

#[test]
fn a_bullet_is_drawn_left_of_the_hanging_text() {
    let presentation = boxed(vec![bulleted(plain("Item"), "•")]);
    let scene = scene(&presentation);
    let ops = text_ops(&scene, 0);
    let marker = ops.iter().find(|op| op.source == "•").expect("the bullet");
    let item = ops.iter().find(|op| op.source == "Item").expect("the text");
    assert!((marker.matrix.e - (BOX_LEFT + INSET)).abs() < 0.01);
    assert!((item.matrix.e - (BOX_LEFT + INSET + 27.0)).abs() < 0.01);
    assert_eq!(marker.matrix.f, item.matrix.f);
}

#[test]
fn hanging_indent_wraps_later_lines_at_the_margin() {
    let long = "alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi omicron pi rho sigma";
    let presentation = boxed(vec![bulleted(plain(long), "•")]);
    let scene = scene(&presentation);
    let ops = text_ops(&scene, 0);
    let lines = baselines(&ops);
    assert!(lines.len() >= 2);
    for op in ops.iter().filter(|op| op.source != "•") {
        assert!(
            op.matrix.e >= BOX_LEFT + INSET + 27.0 - 0.01,
            "{}",
            op.matrix.e
        );
    }
}

#[test]
fn a_right_to_left_bullet_hangs_from_the_right_edge() {
    let presentation = boxed(vec![bulleted(right_to_left(plain("פריט")), "•")]);
    let scene = scene(&presentation);
    let ops = text_ops(&scene, 0);
    let marker = ops.iter().find(|op| op.source == "•").expect("the bullet");
    let item = ops.iter().find(|op| op.source == "פריט").expect("the text");
    assert!(marker.matrix.e > item.matrix.e);
    assert!(marker.matrix.e > BOX_LEFT + BOX_WIDTH - INSET - 40.0);
}

#[test]
fn shrink_text_applies_the_authored_scale_and_line_reduction() {
    let at = |autofit| {
        let presentation = one_slide(vec![text_box_with(
            bounds(BOX_LEFT, 40.0, BOX_WIDTH, 200.0),
            vec![plain("one"), plain("two")],
            autofit,
        )]);
        let scene = scene(&presentation);
        let ops = text_ops(&scene, 0);
        (ops[0].size, ops[1].matrix.f - ops[0].matrix.f)
    };
    let (full, full_gap) = at(AutoFit::Unspecified);
    let (half, half_gap) = at(AutoFit::ShrinkText {
        font_scale_thousandths: Some(50_000),
        line_spacing_reduction_thousandths: Some(10_000),
    });
    assert_eq!(full, 18.0);
    assert_eq!(half, 9.0);
    assert!(
        (half_gap - full_gap * 0.5 * 0.9).abs() < 0.05,
        "{half_gap} {full_gap}"
    );
    let (unscaled, _) = at(AutoFit::ShrinkText {
        font_scale_thousandths: None,
        line_spacing_reduction_thousandths: None,
    });
    assert_eq!(unscaled, 18.0);
}

#[test]
fn runs_keep_their_own_size_and_colour_on_one_line() {
    let mut big = styled("Big", Some("Calibri"), 40.0, true, false);
    big.style.color = Some(rgb(200, 0, 0));
    let small = styled(" small", Some("Calibri"), 10.0, false, false);
    let presentation = boxed(vec![paragraph(vec![big, small])]);
    let scene = scene(&presentation);
    let ops = text_ops(&scene, 0);
    assert_eq!(ops.len(), 2);
    assert_eq!((ops[0].size, ops[0].color), (40.0, rgb(200, 0, 0)));
    assert_eq!((ops[1].size, ops[1].color), (10.0, rgb(0, 0, 0)));
    assert_eq!(ops[0].matrix.f, ops[1].matrix.f);
    assert!(ops[1].matrix.e > ops[0].matrix.e);
}

#[test]
fn bold_and_italic_use_their_own_bundled_faces() {
    let face = |bold, italic| {
        let presentation = boxed(vec![paragraph(vec![styled(
            "x",
            Some("Calibri"),
            18.0,
            bold,
            italic,
        )])]);
        let scene = scene(&presentation);
        text_ops(&scene, 0)[0].face
    };
    let faces = [
        face(false, false),
        face(true, false),
        face(false, true),
        face(true, true),
    ];
    let mut sorted = faces;
    sorted.sort_unstable();
    sorted
        .windows(2)
        .for_each(|pair| assert_ne!(pair[0], pair[1]));
}

#[test]
fn a_tab_advances_to_the_next_inch() {
    let presentation = boxed(vec![plain("a\tb")]);
    let scene = scene(&presentation);
    let ops = text_ops(&scene, 0);
    let b = ops
        .iter()
        .find(|op| op.source == "b")
        .expect("text after the tab");
    assert!(
        (b.matrix.e - (BOX_LEFT + INSET + 72.0)).abs() < 0.01,
        "{}",
        b.matrix.e
    );
}

#[test]
fn a_line_break_starts_a_new_line() {
    let presentation = boxed(vec![paragraph(vec![run("one"), run("\n"), run("two")])]);
    let scene = scene(&presentation);
    let ops = text_ops(&scene, 0);
    assert_eq!(baselines(&ops).len(), 2);
}

#[test]
fn underlined_text_gets_a_rule_under_the_baseline() {
    let mut underlined = styled("Rule", Some("Calibri"), 20.0, false, false);
    underlined.style.underline = true;
    let presentation = boxed(vec![paragraph(vec![underlined])]);
    let scene = scene(&presentation);
    let rules = scene.pages[0]
        .ops
        .iter()
        .filter(|op| matches!(op, Op::Path(path) if path.fill.is_some()))
        .count();
    assert_eq!(rules, 1);
}

#[test]
fn an_empty_paragraph_still_takes_a_line() {
    let with_gap = boxed(vec![plain("one"), paragraph(vec![]), plain("two")]);
    let without = boxed(vec![plain("one"), plain("two")]);
    let (a, b) = (scene(&with_gap), scene(&without));
    let (a, b) = (text_ops(&a, 0), text_ops(&b, 0));
    assert!(a[1].matrix.f - a[0].matrix.f > b[1].matrix.f - b[0].matrix.f + 10.0);
}

#[test]
fn text_in_a_rotated_shape_is_rotated_with_it() {
    use iqleb_core::rich_content::{ObjectFrame, TextBody};
    let frame = ObjectFrame {
        bounds: Some(bounds(100.0, 100.0, 200.0, 50.0)),
        rotation_60000ths: 90 * 60_000,
        ..ObjectFrame::default()
    };
    let presentation = one_slide(vec![framed(
        frame,
        shape(
            iqleb_core::rich_content::ShapeGeometry::Preset(
                iqleb_core::rich_content::PresetGeometry::Rectangle,
            ),
            iqleb_core::rich_content::ShapeFill::None,
            None,
            Some(TextBody {
                paragraphs: vec![plain("Turn")],
                autofit: AutoFit::Unspecified,
                ..TextBody::default()
            }),
        ),
    )]);
    let scene = scene(&presentation);
    let matrix = text_ops(&scene, 0)[0].matrix;
    assert!(matrix.a.abs() < 1e-4 && (matrix.b - 1.0).abs() < 1e-4);
}
