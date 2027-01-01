use crate::common::{inspect, write_file};
use crate::images::tiff_fixtures;

#[test]
fn a_multi_page_tiff_says_a_pdf_conversion_writes_every_page() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "scan.tiff", tiff_fixtures::multipage_tiff());
    let note = inspect(&input).notes.remove(0);
    assert!(
        note.starts_with("3 frames — a conversion to anything but PDF keeps the first"),
        "{note}"
    );
    assert!(
        note.ends_with("a conversion to PDF writes every page."),
        "{note}"
    );
    assert!(!note.contains("  "), "{note}");
}
