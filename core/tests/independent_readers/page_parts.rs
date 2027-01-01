use super::fixtures::{later_section_parts, page_break, FOOTER_TEXTS, HEADER_TEXTS};
use super::support::*;

#[test]
#[ignore]
fn soffice_reads_the_headers_and_footers_of_later_sections() {
    let odt = write_to_disk(&later_section_parts());
    let fodt = soffice_convert(&odt, "fodt");
    for text in HEADER_TEXTS.into_iter().chain(FOOTER_TEXTS) {
        assert!(fodt.contains(text), "{text} missing in {fodt}");
    }
    let body = soffice_text(&odt);
    let expected = iqleb_texts(&iqleb_reading(&odt));
    assert_eq!(&body[body.len() - 3..], &expected[expected.len() - 3..]);
}

#[test]
#[ignore]
fn pandoc_reads_the_body_text_of_every_section() {
    let odt = write_to_disk(&later_section_parts());
    assert_same(
        &pandoc_texts(&pandoc_json(&odt)),
        &[
            "body one".to_owned(),
            "body two".to_owned(),
            "body three".to_owned(),
        ],
    );
}

#[test]
#[ignore]
fn soffice_reads_the_page_break() {
    let odt = write_to_disk(&page_break());
    let html = soffice_convert(&odt, "html");
    assert_eq!(
        html.matches("page-break-before: always").count(),
        1,
        "{html}"
    );
    assert_same(
        &soffice_text(&odt),
        &["page one".to_owned(), "page two".to_owned()],
    );
}

#[test]
#[ignore]
fn pandoc_reads_the_text_around_the_page_break() {
    let odt = write_to_disk(&page_break());
    assert_same(
        &pandoc_texts(&pandoc_json(&odt)),
        &["page one".to_owned(), "page two".to_owned()],
    );
}
