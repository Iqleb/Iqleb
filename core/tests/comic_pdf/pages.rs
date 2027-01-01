use iqleb_core::NoteKind;

use super::support::*;

#[test]
fn pages_follow_the_natural_order_of_entry_names_with_unnumbered_names_sorted_by_text() {
    let dir = tempfile::tempdir().unwrap();
    let input = work(dir.path(), "book.cbz");
    cbz(
        &input,
        &[
            ("Page 10.jpg", &jpeg(10, 7)),
            ("Page 2.jpg", &jpeg(9, 7)),
            ("page 1.png", &png(8, 7)),
            ("cover.jpg", &jpeg(7, 7)),
            ("ch10/1.png", &png(12, 7)),
            ("ch2/1.png", &png(11, 7)),
        ],
    );
    let output = work(dir.path(), "book.pdf");
    convert(&input, &output).unwrap();
    let pdf = Parsed::read(&output);
    assert_eq!(
        page_sizes(&pdf),
        [(11, 7), (12, 7), (7, 7), (8, 7), (9, 7), (10, 7)]
    );
}

#[test]
fn image_pixels_are_unchanged_and_a_double_page_spread_stays_one_page() {
    let dir = tempfile::tempdir().unwrap();
    let input = work(dir.path(), "book.cbz");
    let page = jpeg(6, 9);
    let spread = png(18, 9);
    cbz(&input, &[("01.jpg", &page), ("02.png", &spread)]);
    let output = work(dir.path(), "book.pdf");
    convert(&input, &output).unwrap();
    let pdf = Parsed::read(&output);
    let pages = pdf.pages();
    assert_eq!(pages.len(), 2);
    assert_eq!(pdf.stream(pages[0].image), page);
    assert_eq!(
        pdf.stream(pages[1].image),
        gradient(18, 9).to_rgb8().into_raw()
    );
    assert_eq!(page_sizes(&pdf), [(6, 9), (18, 9)]);
    assert!(pages[1].media[2] > pages[1].media[3]);
}

#[test]
fn entries_that_are_not_pages_are_ignored_and_counted() {
    let dir = tempfile::tempdir().unwrap();
    let input = work(dir.path(), "book.cbz");
    cbz(
        &input,
        &[
            ("01.png", &png(4, 4)),
            ("notes.txt", b"hello"),
            ("Thumbs.db", b"junk"),
            ("__MACOSX/._01.png", b"fork"),
            ("empty.png", b""),
        ],
    );
    let output = work(dir.path(), "book.pdf");
    let report = convert(&input, &output).unwrap();
    assert_eq!(page_sizes(&Parsed::read(&output)).len(), 1);
    let detail = report
        .note_details
        .iter()
        .find(|detail| detail.kind == NoteKind::ComicEntriesIgnored)
        .unwrap();
    assert_eq!(detail.count, Some(4));
    assert!(leftovers(dir.path()).is_empty());
}

#[test]
fn strict_loss_mode_refuses_an_archive_with_ignored_entries_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let input = work(dir.path(), "book.cbz");
    cbz(&input, &[("01.png", &png(4, 4)), ("notes.txt", b"hello")]);
    let output = work(dir.path(), "book.pdf");
    let mut options = pdf_options();
    options.fail_on_loss = true;
    assert!(iqleb_core::convert(&input, &output, &options, |_| {}).is_err());
    assert!(!output.exists());
}
