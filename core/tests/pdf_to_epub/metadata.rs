use super::support::{convert_to_epub, text_page, write_pdf, write_pdf_with};

#[test]
fn the_title_comes_from_the_pdf_info_dictionary() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_pdf_with(
        &directory,
        "named.pdf",
        &[text_page(&["Body"])],
        "",
        Some("Quarterly Report"),
    );
    let (_, mut package, _) = convert_to_epub(&source, &directory).unwrap();

    let opf = package.text("OEBPS/content.opf");
    assert!(
        opf.contains("<dc:title>Quarterly Report</dc:title>"),
        "{opf}"
    );
}

#[test]
fn the_title_falls_back_to_the_file_name() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_pdf(&directory, "untitled-book.pdf", &[text_page(&["Body"])]);
    let (_, mut package, _) = convert_to_epub(&source, &directory).unwrap();

    let opf = package.text("OEBPS/content.opf");
    assert!(opf.contains("<dc:title>untitled-book</dc:title>"), "{opf}");
}

#[test]
fn the_language_comes_from_the_pdf_catalog() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_pdf_with(
        &directory,
        "french.pdf",
        &[text_page(&["Bonjour"])],
        "/Lang (fr-CA)",
        None,
    );
    let (_, mut package, _) = convert_to_epub(&source, &directory).unwrap();

    let opf = package.text("OEBPS/content.opf");
    assert!(opf.contains("<dc:language>fr-CA</dc:language>"), "{opf}");
}

#[test]
fn a_pdf_without_a_language_declares_none() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_pdf(&directory, "plain.pdf", &[text_page(&["Hello"])]);
    let (_, mut package, _) = convert_to_epub(&source, &directory).unwrap();

    let opf = package.text("OEBPS/content.opf");
    assert!(opf.contains("<dc:language>und</dc:language>"), "{opf}");
}

#[test]
fn the_title_and_language_are_read_together() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_pdf_with(
        &directory,
        "both.pdf",
        &[text_page(&["Body"])],
        "/Lang (de)",
        Some("Handbuch"),
    );
    let (_, mut package, _) = convert_to_epub(&source, &directory).unwrap();

    let opf = package.text("OEBPS/content.opf");
    assert!(opf.contains("<dc:title>Handbuch</dc:title>"), "{opf}");
    assert!(opf.contains("<dc:language>de</dc:language>"), "{opf}");
}
