use iqleb_core::NoteKind;

use super::support::*;

fn kinds(report: &iqleb_core::ConvertReport) -> Vec<NoteKind> {
    report
        .note_details
        .iter()
        .map(|detail| detail.kind)
        .collect()
}

#[test]
fn an_unsupported_object_is_listed_by_slide_number() {
    let dir = tempfile::tempdir().unwrap();
    let (_, report) = to_pdf(&render_deck("unsupported-chart"), dir.path());
    assert!(kinds(&report).contains(&NoteKind::SlideObjectsUnsupported));
    let note = report
        .notes
        .iter()
        .find(|note| note.starts_with("Objects Iqleb cannot draw"))
        .expect("the placeholder note");
    assert!(note.contains("chart on slide 1"), "{note}");
}

#[test]
fn hidden_slides_are_included_and_named() {
    let dir = tempfile::tempdir().unwrap();
    let (output, report) = to_pdf(&render_deck("hidden-slide"), dir.path());
    assert_eq!(page_count(&std::fs::read(output).unwrap()), 3);
    assert!(kinds(&report).contains(&NoteKind::HiddenSlidesIncluded));
    assert!(report
        .notes
        .iter()
        .any(|note| note == "Hidden slides are included as authored: slide 2."));
}

#[test]
fn a_substituted_font_is_reported_with_the_face_used() {
    let dir = tempfile::tempdir().unwrap();
    let (_, report) = to_pdf(&render_deck("fonts"), dir.path());
    assert!(kinds(&report).contains(&NoteKind::SlideFontsSubstituted));
    assert!(report.notes.iter().any(|note| note.contains("drawn as")));
}

#[test]
fn notes_animations_and_transitions_are_listed_as_not_drawn() {
    let dir = tempfile::tempdir().unwrap();
    let (_, report) = to_pdf(&corpus("powerpoint-shaped.pptx"), dir.path());
    assert!(kinds(&report).contains(&NoteKind::SlideContentNotDrawn));
    let note = report
        .notes
        .iter()
        .find(|note| note.starts_with("Not drawn in the PDF"))
        .expect("the not drawn note");
    assert!(note.contains("animations on slide 3"), "{note}");
    assert!(note.contains("transitions on slide 3"), "{note}");
    assert!(note.contains("speaker notes of 1 slide"), "{note}");
}
