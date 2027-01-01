use iqleb_core::NoteKind;

use super::support::{export_cells, extract, extracted_words, fixture, to_pdf, words, Extracted};

fn chars(words: &[String]) -> Vec<char> {
    let mut chars: Vec<char> = words.iter().flat_map(|word| word.chars()).collect();
    chars.sort_unstable();
    chars
}

fn converted(name: &str) -> (Extracted, Vec<Vec<String>>, iqleb_core::ConvertReport) {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture(name);
    let (pdf, report) = to_pdf(&input, dir.path());
    (extract(&pdf), export_cells(&input, dir.path()), report)
}

#[test]
fn every_corpus_value_is_present_and_has_a_glyph() {
    for name in [
        "mixed-rtl-ltr.csv",
        "arabic-joining.csv",
        "combining-marks.csv",
        "ligatures.csv",
        "wide-table.csv",
        "unbreakable.csv",
        "header-only.csv",
    ] {
        let (pdf, cells, report) = converted(name);
        let pages = pdf.pages.len();
        assert_eq!(
            report.document.as_ref().unwrap().pages,
            Some(pages),
            "{name}"
        );
        assert_eq!(
            chars(&extracted_words(&pdf.pages)),
            chars(&words(&cells, pages)),
            "{name}"
        );
        assert!(
            report
                .note_details
                .iter()
                .all(|detail| detail.kind != NoteKind::MissingGlyphs),
            "{name}"
        );
    }
}

#[test]
fn right_to_left_and_ligature_words_extract_in_logical_order() {
    for name in ["arabic-joining.csv", "ligatures.csv", "combining-marks.csv"] {
        let (pdf, cells, _) = converted(name);
        assert_eq!(extracted_words(&pdf.pages), words(&cells, 1), "{name}");
    }
}

#[test]
fn left_to_right_values_extract_in_table_order() {
    let (pdf, cells, _) = converted("ligatures.csv");
    let expected: Vec<String> = cells.into_iter().flatten().collect();
    assert_eq!(pdf.pages, vec![expected]);
}

#[test]
fn characters_without_a_glyph_print_a_box_and_are_counted_with_their_page() {
    for (name, count, listed) in [
        ("cjk-and-hangul.csv", 9, "U+6F22 on page 1"),
        ("missing-glyphs.csv", 3, "U+1F600 on page 1"),
    ] {
        let (pdf, _, report) = converted(name);
        let detail = report
            .note_details
            .iter()
            .find(|detail| detail.kind == NoteKind::MissingGlyphs)
            .unwrap();
        assert_eq!(detail.count, Some(count), "{name}");
        assert!(
            report.notes.iter().any(|note| note.contains(listed)),
            "{name}: {:?}",
            report.notes
        );
        let boxes = extracted_words(&pdf.pages)
            .iter()
            .flat_map(|word| word.chars())
            .filter(|&c| c == '\u{FFFD}')
            .count();
        assert_eq!(boxes as u64, count, "{name}");
    }
}

#[test]
fn converting_the_same_table_twice_writes_identical_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture("mixed-rtl-ltr.csv");
    let (first, _) = to_pdf(&input, dir.path());
    let first = std::fs::read(first).unwrap();
    let (second, _) = to_pdf(&input, dir.path());
    assert_eq!(first, std::fs::read(second).unwrap());
}

#[test]
fn a_fixed_table_writes_the_pinned_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("pinned.pdf");
    let options = iqleb_core::ConvertOptions {
        pdf: iqleb_core::PdfPageOptions::new(iqleb_core::PdfPageSize::A4, 10).unwrap(),
        ..super::support::pdf_options()
    };
    iqleb_core::convert(&fixture("pinned.csv"), &output, &options, |_| {}).unwrap();
    assert!(
        std::fs::read(&output).unwrap() == std::fs::read(fixture("pinned.pdf")).unwrap(),
        "the PDF for pinned.csv changed; inspect it, then replace core/tests/fixtures/text-layout/pinned.pdf with `iqleb convert pinned.csv --to pdf --margin 10`"
    );
}
