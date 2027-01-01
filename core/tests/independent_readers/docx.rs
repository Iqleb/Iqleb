use super::fixtures::{bullets_and_decimals, lists, picture, right_to_left, structure, tables};
use super::lists::{iqleb_entries, pandoc_entries};
use super::pictures::png_bytes;
use super::support::*;

#[test]
#[ignore]
fn soffice_reads_the_text_of_every_docx_in_order() {
    for document in [structure(), tables(), right_to_left()] {
        let docx = docx_on_disk(&document);
        assert_same(&soffice_text(&docx), &iqleb_texts(&document));
    }
}

#[test]
#[ignore]
fn soffice_reads_every_docx_list_item_with_its_marker() {
    let document = bullets_and_decimals();
    let lines = soffice_text(&docx_on_disk(&document));
    assert_lines_end_with(&lines, &iqleb_texts(&document));
    for (line, paragraph) in lines.iter().zip(paragraphs_in_order(&document)) {
        if let Some(item) = paragraph.list.as_ref().filter(|item| item.number.is_some()) {
            assert!(
                line.starts_with(&item.marker),
                "{line:?} lacks {:?}",
                item.marker
            );
        }
    }
}

#[test]
#[ignore]
fn soffice_exposes_the_docx_headings_link_and_tables() {
    let html = soffice_convert(&docx_on_disk(&structure()), "html");
    assert_eq!(html.matches("<h1").count(), 1, "{html}");
    assert_eq!(html.matches("<h2").count(), 1, "{html}");
    assert!(html.contains("href=\"https://example.org/page\""), "{html}");
    let html = soffice_convert(&docx_on_disk(&tables()), "html");
    assert_eq!(html.matches("<table").count(), 2, "{html}");
    assert_eq!(html.matches("<td").count(), 7, "{html}");
}

#[test]
#[ignore]
fn pandoc_reads_the_text_of_every_docx_in_order() {
    for document in [structure(), lists(), tables(), right_to_left()] {
        let json = pandoc_json(&docx_on_disk(&document));
        assert_same(&pandoc_texts(&json), &iqleb_texts(&document));
    }
}

#[test]
#[ignore]
fn pandoc_reads_docx_list_nesting_and_numbering_styles() {
    let document = bullets_and_decimals();
    let mut actual = Vec::new();
    pandoc_entries(
        &pandoc_json(&docx_on_disk(&document))["blocks"],
        0,
        &mut actual,
    );
    assert_eq!(actual, iqleb_entries(&document));
}

#[test]
#[ignore]
fn pandoc_finds_the_picture_of_a_docx_unchanged() {
    let png = png_bytes();
    let docx = docx_on_disk(&picture(&png));
    assert_eq!(pandoc_media(&docx), [png]);
}
