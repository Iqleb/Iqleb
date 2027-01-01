use iqleb_core::rich_content::{Link, Run};
use iqleb_core::ConversionCancellation;

use super::support::*;

fn linked(text: &str, target: &str) -> Run {
    Run {
        link: Some(Link {
            target: target.to_owned(),
            title: None,
        }),
        ..styled(text, Some("Calibri"), 18.0, false, false)
    }
}

fn pdf_text(scene: &iqleb_core::slide_render::Scene) -> String {
    String::from_utf8_lossy(&pdf_bytes(scene)).into_owned()
}

fn rect_of(text: &str) -> Vec<f32> {
    let start = text.find("/Rect [").expect("an annotation rectangle") + "/Rect [".len();
    let end = start + text[start..].find(']').unwrap();
    text[start..end]
        .split_whitespace()
        .map(|value| value.parse().unwrap())
        .collect()
}

#[test]
fn a_hyperlinked_run_becomes_a_link_annotation_on_its_page() {
    let presentation = deck(vec![
        vec![text_box(
            bounds(40.0, 40.0, 640.0, 100.0),
            vec![paragraph(vec![
                run("See "),
                linked("the page", "https://example.com/a"),
            ])],
        )],
        vec![text_box(
            bounds(40.0, 40.0, 640.0, 100.0),
            vec![plain("No link here")],
        )],
    ]);
    let text = pdf_text(&scene(&presentation));
    assert_eq!(text.matches("/Subtype /Link").count(), 1);
    assert_eq!(text.matches("/Annots [").count(), 1);
    assert!(text.contains("/A << /S /URI /URI (https://example.com/a) >>"));
    let rect = rect_of(&text);
    assert_eq!(rect.len(), 4);
    assert!(
        rect[0] >= 40.0 && rect[0] < rect[2] && rect[2] <= 680.0,
        "{rect:?}"
    );
    assert!(rect[1] < rect[3], "{rect:?}");
    assert!(rect[1] >= 0.0 && rect[3] <= 405.0, "{rect:?}");
    assert!(rect[3] > 405.0 - 140.0, "{rect:?}");
}

#[test]
fn a_target_is_escaped_into_a_pdf_string() {
    let presentation = one_slide(vec![text_box(
        bounds(40.0, 40.0, 640.0, 100.0),
        vec![paragraph(vec![linked(
            "x",
            "https://example.com/a(b)c\\d é",
        )])],
    )]);
    let text = pdf_text(&scene(&presentation));
    assert!(
        text.contains("/URI (https://example.com/a\\(b\\)c\\\\d%20%C3%A9)"),
        "{text}"
    );
}

#[test]
fn a_wrapped_link_has_one_annotation_per_line() {
    let long = "word ".repeat(60);
    let presentation = one_slide(vec![text_box(
        bounds(40.0, 40.0, 300.0, 300.0),
        vec![paragraph(vec![linked(&long, "https://example.com/long")])],
    )]);
    let text = pdf_text(&scene(&presentation));
    assert!(text.matches("/Subtype /Link").count() > 1);
}

#[test]
fn a_long_target_is_written_once_for_all_its_annotations() {
    let target = format!("https://example.com/{}", "a".repeat(600));
    let slide = || {
        vec![text_box(
            bounds(40.0, 40.0, 300.0, 300.0),
            vec![paragraph(vec![linked(&"word ".repeat(60), &target)])],
        )]
    };
    let text = pdf_text(&scene(&deck(vec![slide(), slide()])));
    let annotations = text.matches("/Subtype /Link").count();
    assert!(annotations > 2, "{annotations}");
    assert_eq!(text.matches(&target).count(), 1);
    assert_eq!(text.matches("/S /URI").count(), 1);
    assert!(!text.contains("/A <<"));
}

#[test]
fn a_deck_without_links_or_metadata_has_no_annotations_or_information() {
    let presentation = one_slide(vec![text_box(
        bounds(40.0, 40.0, 640.0, 100.0),
        vec![plain("Plain")],
    )]);
    let text = pdf_text(&scene(&presentation));
    assert!(!text.contains("/Annots"));
    assert!(!text.contains("/Info"));
}

#[test]
fn the_title_and_authors_fill_the_information_dictionary() {
    let mut presentation = one_slide(vec![]);
    presentation.metadata.title = Some("Résumé".to_owned());
    presentation.metadata.authors = vec!["A".to_owned(), "B".to_owned()];
    let text = pdf_text(&scene(&presentation));
    assert!(text.contains("/Title <FEFF005200E900730075006D00E9>"));
    assert!(text.contains("/Author <FEFF0041002C00200042>"));
    assert!(text.contains(" /Info "));
}

#[test]
fn progress_counts_each_slide_written() {
    let presentation = deck(vec![vec![], vec![], vec![]]);
    let scene = scene(&presentation);
    let mut seen = Vec::new();
    scene
        .write_pdf_with_progress(Vec::new(), &ConversionCancellation::new(), &mut |done| {
            seen.push(done)
        })
        .expect("the scene writes a PDF");
    assert_eq!(seen, [1, 2, 3]);
}
