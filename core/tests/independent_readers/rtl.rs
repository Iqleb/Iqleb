use super::fixtures::right_to_left;
use super::support::*;

#[test]
#[ignore]
fn soffice_keeps_right_to_left_text_and_direction() {
    let odt = write_to_disk(&right_to_left());
    let expected = iqleb_texts(&iqleb_reading(&odt));
    assert_same(&soffice_text(&odt), &expected);
    let html = soffice_convert(&odt, "html");
    assert_eq!(html.matches("<p dir=\"rtl\"").count(), 2, "{html}");
}

#[test]
#[ignore]
fn pandoc_keeps_right_to_left_text() {
    let odt = write_to_disk(&right_to_left());
    let expected = iqleb_texts(&iqleb_reading(&odt));
    assert_same(&pandoc_texts(&pandoc_json(&odt)), &expected);
}
