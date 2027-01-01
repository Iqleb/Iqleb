use std::cell::RefCell;

use iqleb_core::rich_content::read_pptx;
use iqleb_core::{convert_with_cancellation, ConversionCancellation};

use super::support::{convert, deck, options, pdf, source, Page, LETTER};

const LINE: &str = "BT /F1 12 Tf 72 720 Td (Text) Tj ET";

#[test]
fn identical_input_gives_identical_bytes_and_the_written_deck_reopens() {
    let directory = tempfile::tempdir().unwrap();
    let bytes = pdf(LETTER, &[Page::Content(LINE), Page::Content(LINE)]);
    let input = source(directory.path(), "a.pdf", &bytes);
    let (first, second) = (
        directory.path().join("first.pptx"),
        directory.path().join("second.pptx"),
    );
    convert(&input, &first).unwrap();
    convert(&input, &second).unwrap();
    assert_eq!(
        std::fs::read(&first).unwrap(),
        std::fs::read(&second).unwrap()
    );
    assert_eq!(read_pptx(&first).unwrap().presentation.slides.len(), 2);
}

#[test]
fn progress_advances_by_page_and_ends_complete() {
    let directory = tempfile::tempdir().unwrap();
    let bytes = pdf(
        LETTER,
        &[
            Page::Content(LINE),
            Page::Content(LINE),
            Page::Content(LINE),
        ],
    );
    let input = source(directory.path(), "a.pdf", &bytes);
    let output = directory.path().join("a.pptx");
    let seen = RefCell::new(Vec::new());
    iqleb_core::convert(&input, &output, &options(), |progress| {
        seen.borrow_mut().push((progress.rows, progress.total_rows));
    })
    .unwrap();
    let seen = seen.into_inner();
    assert!(
        seen.windows(2).all(|pair| pair[0].0 <= pair[1].0),
        "{seen:?}"
    );
    let (rows, total) = *seen.last().unwrap();
    assert_eq!(Some(rows), total);
    assert!(seen.len() >= 4, "{seen:?}");
}

#[test]
fn a_cancelled_conversion_keeps_the_destination_and_the_source() {
    let directory = tempfile::tempdir().unwrap();
    let input = source(
        directory.path(),
        "a.pdf",
        &pdf(LETTER, &[Page::Content(LINE)]),
    );
    let before = std::fs::read(&input).unwrap();
    let output = directory.path().join("a.pptx");
    std::fs::write(&output, b"previous").unwrap();
    let cancellation = ConversionCancellation::new();
    cancellation.cancel();
    let error =
        convert_with_cancellation(&input, &output, &options(), &cancellation, |_| {}).unwrap_err();
    assert_eq!(error.kind(), "cancelled", "{error}");
    assert_eq!(std::fs::read(&output).unwrap(), b"previous");
    assert_eq!(std::fs::read(&input).unwrap(), before);
}

#[test]
fn the_report_says_text_and_pictures_only_and_no_editable_structure() {
    let directory = tempfile::tempdir().unwrap();
    let (_, report, _) = deck(directory.path(), &pdf(LETTER, &[Page::Content(LINE)]));
    let note = report
        .notes
        .iter()
        .find(|note| note.contains("one slide"))
        .expect("positioned-slides note");
    assert!(
        note.contains("No master, layout or editable structure"),
        "{note}"
    );
    assert!(
        !note.contains("not carried")
            && note.contains("font names")
            && note.contains("font files are not embedded"),
        "{note}"
    );
}

#[test]
fn an_existing_destination_is_not_replaced_when_the_conversion_is_refused() {
    let directory = tempfile::tempdir().unwrap();
    let input = source(
        directory.path(),
        "a.pdf",
        &pdf(
            "0 0 30 30",
            &[Page::Content("BT /F1 4 Tf 1 20 Td (a) Tj ET")],
        ),
    );
    let output = directory.path().join("a.pptx");
    std::fs::write(&output, b"previous").unwrap();
    assert!(convert(&input, &output).is_err());
    assert_eq!(std::fs::read(&output).unwrap(), b"previous");
}
