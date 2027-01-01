use super::{convert, page_count, pdf_text, picture};
use crate::common::{stderr_of, stdout_of};

#[test]
fn an_image_converts_to_a_pdf_beside_it() {
    let dir = tempfile::tempdir().unwrap();
    let input = picture(dir.path(), "photo.png", 40, 20);
    let output = convert(&["--to", "pdf"], &[&input]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let pdf = dir.path().join("photo.pdf");
    assert!(pdf_text(&pdf).starts_with("%PDF-1.7"));
    assert_eq!(page_count(&pdf), 1);
    assert!(stdout_of(&output).contains("1 page; one image per page"));
}

#[test]
fn a_pdf_destination_names_the_target() {
    let dir = tempfile::tempdir().unwrap();
    let input = picture(dir.path(), "photo.jpg", 40, 20);
    let pdf = dir.path().join("out.pdf");
    let output = convert(
        &["-o", pdf.to_str().unwrap(), "--page-size", "a4"],
        &[&input],
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(pdf_text(&pdf).contains("/MediaBox [0 0 841.8898 595.2756]"));
}

#[test]
fn a_letter_page_with_a_margin_is_portrait_for_a_tall_image() {
    let dir = tempfile::tempdir().unwrap();
    let input = picture(dir.path(), "tall.png", 20, 40);
    let output = convert(
        &["--to", "pdf", "--page-size", "LETTER", "--margin", "10"],
        &[&input],
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(pdf_text(&dir.path().join("tall.pdf")).contains("/MediaBox [0 0 612 792]"));
}
