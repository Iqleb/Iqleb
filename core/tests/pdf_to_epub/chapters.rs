use super::support::{convert_to_epub, text_page, write_pdf};

#[test]
fn a_pdf_without_headings_splits_into_bounded_chapters() {
    let directory = tempfile::tempdir().unwrap();
    let line = "x".repeat(90);
    let lines: Vec<&str> = std::iter::repeat_n(line.as_str(), 36).collect();
    let pages: Vec<String> = (0..140).map(|_| text_page(&lines)).collect();
    let source = write_pdf(&directory, "long.pdf", &pages);
    let (_, mut package, _) = convert_to_epub(&source, &directory).unwrap();

    let chapters = package.chapters();
    assert!(chapters.len() > 1, "{chapters:?}");
    for chapter in chapters {
        assert!(package.text(&chapter).len() < 300 * 1024, "{chapter}");
    }
    let opf = package.text("OEBPS/content.opf");
    assert!(opf.contains("<itemref idref=\"chapter-0002\"/>"), "{opf}");
}
