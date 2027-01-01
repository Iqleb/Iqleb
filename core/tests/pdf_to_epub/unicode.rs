use super::support::{convert_to_epub, text_page, write_pdf};
use crate::pdf_to_docx_support::{sorted_characters, ARABIC, HEBREW, MIXED};

#[test]
fn arabic_hebrew_and_mixed_scripts_keep_their_text_and_direction() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_pdf(
        &directory,
        "scripts.pdf",
        &[text_page(&[ARABIC, HEBREW, MIXED])],
    );
    let (_, mut package, _) = convert_to_epub(&source, &directory).unwrap();

    let body = package.body_text();
    for expected in [ARABIC, HEBREW] {
        let wanted = sorted_characters(expected);
        assert!(
            body.split("</p>").any(|paragraph| sorted_characters(
                paragraph.rsplit('>').next().unwrap()
            ) == wanted),
            "{body}"
        );
    }
    assert!(body.contains("dir=\"rtl\""), "{body}");
}

#[test]
fn a_right_to_left_document_sets_the_package_direction() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_pdf(
        &directory,
        "arabic.pdf",
        &[text_page(&[ARABIC, ARABIC, ARABIC])],
    );
    let (_, mut package, _) = convert_to_epub(&source, &directory).unwrap();

    let opf = package.text("OEBPS/content.opf");
    assert!(opf.contains("page-progression-direction=\"rtl\""), "{opf}");
}
