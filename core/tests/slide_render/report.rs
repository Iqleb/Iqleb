use iqleb_core::rich_content::{
    ObjectContent, PresetGeometry, ShapeFill, ShapeGeometry, SlideElement, UnsupportedKind,
};
use iqleb_core::slide_render::Op;

use super::support::*;

#[test]
fn every_unsupported_kind_draws_a_labelled_hatched_placeholder_and_a_report_line() {
    for (kind, label) in [
        (UnsupportedKind::Chart, "chart"),
        (UnsupportedKind::SmartArt, "smartart"),
        (UnsupportedKind::OleObject, "ole-object"),
        (UnsupportedKind::Media, "media"),
        (UnsupportedKind::Ink, "ink"),
        (UnsupportedKind::Model3d, "3d-model"),
        (UnsupportedKind::Metafile, "metafile"),
        (UnsupportedKind::PictureFormat, "picture-format"),
        (UnsupportedKind::Other, "other"),
    ] {
        let presentation = deck(vec![
            vec![],
            vec![unsupported(bounds(10.0, 10.0, 200.0, 100.0), kind)],
        ]);
        let scene = scene(&presentation);
        assert_eq!(
            scene.report.unsupported.get(label),
            Some(&vec![2]),
            "{label}"
        );
        let counts = counts(&scene.pages[1].ops);
        assert!(counts["path"] >= 2, "{label}: frame and hatch");
        assert_eq!(drawn_text(&scene, 1), label);
    }
}

#[test]
fn the_report_lists_each_slide_once_per_kind_in_order() {
    let chart = || unsupported(bounds(0.0, 0.0, 50.0, 50.0), UnsupportedKind::Chart);
    let presentation = deck(vec![vec![chart(), chart()], vec![], vec![chart()]]);
    let scene = scene(&presentation);
    assert_eq!(scene.report.unsupported.get("chart"), Some(&vec![1, 3]));
}

#[test]
fn an_unsupported_shape_geometry_is_a_placeholder_and_keeps_its_text() {
    use iqleb_core::rich_content::{AutoFit, TextBody};
    let presentation = one_slide(vec![object(
        Some(bounds(10.0, 10.0, 200.0, 100.0)),
        shape(
            ShapeGeometry::Unsupported("cloud".to_owned()),
            ShapeFill::None,
            None,
            Some(TextBody {
                paragraphs: vec![plain("Kept")],
                autofit: AutoFit::Unspecified,
                ..TextBody::default()
            }),
        ),
    )]);
    let scene = scene(&presentation);
    assert_eq!(scene.report.unsupported.get("shape cloud"), Some(&vec![1]));
    assert!(drawn_text(&scene, 0).contains("Kept"));
    assert!(drawn_text(&scene, 0).contains("shape"));
}

#[test]
fn hidden_slides_are_rendered_and_listed() {
    let mut presentation = deck(vec![
        vec![rectangle(bounds(0.0, 0.0, 10.0, 10.0), rgb(0, 0, 0))],
        vec![rectangle(bounds(0.0, 0.0, 10.0, 10.0), rgb(0, 0, 0))],
    ]);
    presentation.slides[1].hidden = true;
    let scene = scene(&presentation);
    assert_eq!(scene.pages.len(), 2);
    assert_eq!(scene.report.hidden_slides, vec![2]);
    assert_eq!(scene.pages[1].ops.len(), 1);
}

#[test]
fn animations_transitions_and_notes_are_counted_not_drawn() {
    let mut presentation = deck(vec![vec![], vec![]]);
    presentation.slides[0].has_animation = true;
    presentation.slides[1].has_transition = true;
    presentation.slides[1].notes = vec![plain("speaker notes")];
    let scene = scene(&presentation);
    assert_eq!(scene.report.animation_slides, vec![1]);
    assert_eq!(scene.report.transition_slides, vec![2]);
    assert_eq!(scene.report.slides_with_notes, 1);
    assert!(scene.pages[1].ops.is_empty());
}

#[test]
fn font_substitutions_are_reported_per_slide() {
    let run = |family| styled("x", Some(family), 18.0, false, false);
    let presentation = deck(vec![
        vec![text_box(
            bounds(0.0, 0.0, 100.0, 50.0),
            vec![paragraph(vec![run("Calibri")])],
        )],
        vec![text_box(
            bounds(0.0, 0.0, 100.0, 50.0),
            vec![paragraph(vec![
                run("Arial"),
                run("Segoe UI"),
                run("Calibri"),
            ])],
        )],
    ]);
    let scene = scene(&presentation);
    let found: Vec<(String, &str, Vec<usize>)> = scene
        .report
        .substitutions
        .iter()
        .map(|entry| (entry.requested.clone(), entry.used, entry.slides.clone()))
        .collect();
    assert_eq!(
        found,
        vec![
            ("Calibri".to_owned(), "Carlito", vec![1, 2]),
            ("Arial".to_owned(), "Arimo", vec![2]),
            ("Segoe UI".to_owned(), "Noto Sans", vec![2]),
        ]
    );
}

#[test]
fn a_bold_run_without_a_bold_face_is_reported_not_faked() {
    let presentation = one_slide(vec![text_box(
        bounds(0.0, 0.0, 100.0, 50.0),
        vec![paragraph(vec![styled(
            "x",
            Some("Segoe UI"),
            18.0,
            true,
            false,
        )])],
    )]);
    let scene = scene(&presentation);
    assert_eq!(
        scene.report.downgrades.get("bold text without a bold face"),
        Some(&vec![1])
    );
}

#[test]
fn unsupported_fills_are_downgraded_with_a_report_line() {
    let presentation = one_slide(vec![object(
        Some(bounds(0.0, 0.0, 50.0, 50.0)),
        shape(
            ShapeGeometry::Preset(PresetGeometry::Rectangle),
            ShapeFill::Unsupported("pattern".to_owned()),
            None,
            None,
        ),
    )]);
    let scene = scene(&presentation);
    assert_eq!(scene.report.downgrades.get("pattern fill"), Some(&vec![1]));
}

#[test]
fn an_object_without_a_frame_is_reported_not_lost_silently() {
    let presentation = one_slide(vec![object(
        None,
        shape(
            ShapeGeometry::Preset(PresetGeometry::Rectangle),
            ShapeFill::Solid(rgb(0, 0, 0)),
            None,
            None,
        ),
    )]);
    let scene = scene(&presentation);
    assert!(scene.pages[0].ops.is_empty());
    assert_eq!(
        scene.report.downgrades.get("object without a frame"),
        Some(&vec![1])
    );
}

#[test]
fn characters_no_bundled_face_covers_are_counted_with_their_slides() {
    let presentation = deck(vec![
        vec![],
        vec![text_box(
            bounds(0.0, 0.0, 300.0, 50.0),
            vec![plain("a漢b😀")],
        )],
    ]);
    let scene = scene(&presentation);
    assert_eq!(scene.report.missing_glyphs.count, 2);
    assert_eq!(
        scene.report.missing_glyphs.first,
        vec![('漢', 2), ('😀', 2)]
    );
}

#[test]
fn the_missing_character_list_stops_at_twenty() {
    let presentation = one_slide(vec![text_box(
        bounds(0.0, 0.0, 600.0, 200.0),
        vec![plain(&"漢".repeat(30))],
    )]);
    let scene = scene(&presentation);
    assert_eq!(scene.report.missing_glyphs.count, 30);
    assert_eq!(scene.report.missing_glyphs.first.len(), 20);
}

#[test]
fn a_picture_that_does_not_decode_is_a_placeholder_with_a_report_line() {
    let mut presentation = one_slide(vec![]);
    let image = picture(
        &mut presentation,
        "broken.png",
        b"not a png".to_vec(),
        "image/png",
    );
    presentation.slides[0].elements.push(object(
        Some(bounds(0.0, 0.0, 100.0, 100.0)),
        ObjectContent::Picture(image),
    ));
    let scene = scene(&presentation);
    assert_eq!(
        scene.report.unsupported.get("picture-undecodable"),
        Some(&vec![1])
    );
    assert_eq!(drawn_text(&scene, 0), "picture");
}

#[test]
fn a_clean_deck_has_an_empty_report() {
    let presentation = one_slide(vec![
        rectangle(bounds(0.0, 0.0, 10.0, 10.0), rgb(0, 0, 0)),
        SlideElement::Paragraph {
            paragraph: plain("hello").paragraph,
            position: Some(bounds(10.0, 10.0, 200.0, 40.0)),
        },
    ]);
    let scene = scene(&presentation);
    assert!(scene.report.unsupported.is_empty() && scene.report.downgrades.is_empty());
    assert!(scene.report.hidden_slides.is_empty() && scene.report.missing_glyphs.count == 0);
    assert!(scene.pages[0]
        .ops
        .iter()
        .any(|op| matches!(op, Op::Text(_))));
}
