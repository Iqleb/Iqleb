use iqleb_core::{NoteKind, OutputFormat, SheetSelector};

use super::support::{convert, convert_png, deck, kinds, options};

#[test]
fn without_a_page_the_first_slide_is_written_and_the_slide_count_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let (output, result) = convert_png("multi-slide", dir.path(), None);
    let report = result.unwrap();
    assert!(output.exists());
    let chosen = report
        .note_details
        .iter()
        .find(|detail| detail.kind == NoteKind::SlideChosen)
        .expect("a slideChosen note");
    assert!(chosen.count.unwrap() > 1);
    assert!(report.notes.iter().any(|note| note.contains("--page all")));
}

#[test]
fn a_page_index_writes_that_slide_and_no_slide_chosen_note() {
    let dir = tempfile::tempdir().unwrap();
    let first = convert_png("multi-slide", dir.path(), Some(0));
    let first_bytes = std::fs::read(&first.0).unwrap();
    first.1.unwrap();
    let (output, result) = convert_png("multi-slide", dir.path(), Some(1));
    let report = result.unwrap();
    assert!(!kinds(&report).contains(&NoteKind::SlideChosen));
    assert_ne!(std::fs::read(output).unwrap(), first_bytes);
}

#[test]
fn a_page_past_the_last_slide_names_the_slide_count() {
    let dir = tempfile::tempdir().unwrap();
    let (output, result) = convert_png("multi-slide", dir.path(), Some(99));
    let message = result.unwrap_err().to_string();
    assert!(
        message.starts_with("Slide index 99 is out of range"),
        "{message}"
    );
    assert!(message.contains("slides"), "{message}");
    assert!(!output.exists());
}

#[test]
fn a_page_name_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut options = options(OutputFormat::Png, None);
    options.sheet = Some(SheetSelector::Name("intro".into()));
    let (_, result) = convert(&deck("multi-slide"), dir.path(), &options);
    assert!(result.unwrap_err().to_string().contains("'intro'"));
}

#[test]
fn a_hidden_slide_is_written_and_named_in_a_note() {
    let dir = tempfile::tempdir().unwrap();
    let hidden = (0..4)
        .find_map(|index| {
            let (output, result) = convert_png("hidden-slide", dir.path(), Some(index));
            let report = result.ok()?;
            report
                .notes
                .iter()
                .any(|note| note.contains("Hidden slides are included"))
                .then(|| output.exists())
        })
        .expect("one slide of the deck is hidden");
    assert!(hidden);
}

#[test]
fn a_deck_replaced_between_conversions_is_read_again() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("deck.pptx");
    std::fs::copy(deck("small-slide"), &input).unwrap();
    let (output, result) = convert(&input, dir.path(), &options(OutputFormat::Png, Some(0)));
    result.unwrap();
    let before = std::fs::read(&output).unwrap();
    std::fs::copy(deck("rtl-arabic"), &input).unwrap();
    let (output, result) = convert(&input, dir.path(), &options(OutputFormat::Png, Some(0)));
    result.unwrap();
    assert_ne!(std::fs::read(output).unwrap(), before);
}
