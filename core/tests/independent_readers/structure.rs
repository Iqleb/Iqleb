use super::fixtures::structure;
use super::support::*;

#[test]
#[ignore]
fn soffice_reads_every_paragraph_in_order() {
    let odt = write_to_disk(&structure());
    let expected = iqleb_texts(&iqleb_reading(&odt));
    assert_same(&soffice_text(&odt), &expected);
}

#[test]
#[ignore]
fn soffice_exposes_the_heading_levels_and_the_link() {
    let odt = write_to_disk(&structure());
    let html = soffice_convert(&odt, "html");
    assert_eq!(html.matches("<h1").count(), 1, "{html}");
    assert_eq!(html.matches("<h2").count(), 1, "{html}");
    assert!(html.contains("href=\"https://example.org/page\""), "{html}");
}

#[test]
#[ignore]
fn pandoc_reads_every_paragraph_in_order() {
    let odt = write_to_disk(&structure());
    let expected = iqleb_texts(&iqleb_reading(&odt));
    assert_same(&pandoc_texts(&pandoc_json(&odt)), &expected);
}

#[test]
#[ignore]
fn pandoc_exposes_the_heading_levels_and_the_link() {
    let odt = write_to_disk(&structure());
    let json = pandoc_json(&odt).to_string();
    assert!(json.contains("{\"t\":\"Header\",\"c\":[1,"), "{json}");
    assert!(json.contains("{\"t\":\"Header\",\"c\":[2,"), "{json}");
    assert!(json.contains("\"https://example.org/page\""), "{json}");
}
