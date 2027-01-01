use super::{assert_refused, convert, pdf_text, picture};
use crate::common::{stderr_of, write_file};
use std::path::{Path, PathBuf};

const REFUSAL: &str = "isn't valid — expected JPEG: the file is truncated or empty";

fn whole_jpeg(dir: &Path) -> Vec<u8> {
    std::fs::read(picture(dir, "whole.jpg", 60, 90)).unwrap()
}

fn cut_at(dir: &Path, bytes: &[u8], length: usize) -> PathBuf {
    write_file(dir, "cut.jpg", &bytes[..length])
}

fn cut_lengths(bytes: &[u8]) -> [usize; 3] {
    [bytes.len() / 2, bytes.len() * 9 / 10, bytes.len() - 10]
}

#[test]
fn a_jpeg_without_its_end_marker_is_refused_for_pdf_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = whole_jpeg(dir.path());
    for length in cut_lengths(&bytes) {
        let input = cut_at(dir.path(), &bytes, length);
        let pdf = dir.path().join("cut.pdf");
        let output = convert(&["--to", "pdf", "-o", pdf.to_str().unwrap()], &[&input]);
        assert_refused(&output, REFUSAL);
        assert!(!pdf.exists(), "cut at {length} wrote a PDF");
    }
}

#[test]
fn a_jpeg_without_its_end_marker_publishes_nothing_with_combine() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = whole_jpeg(dir.path());
    let valid = picture(dir.path(), "valid.png", 40, 20);
    for length in cut_lengths(&bytes) {
        let input = cut_at(dir.path(), &bytes, length);
        let pdf = dir.path().join("album.pdf");
        let output = convert(
            &["--combine", "-o", pdf.to_str().unwrap()],
            &[&valid, &input],
        );
        assert_refused(&output, REFUSAL);
        assert!(!pdf.exists(), "cut at {length} published a PDF");
    }
}

#[test]
fn a_refused_combine_keeps_an_existing_output() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = whole_jpeg(dir.path());
    let input = cut_at(dir.path(), &bytes, bytes.len() / 2);
    let valid = picture(dir.path(), "valid.png", 40, 20);
    let pdf = write_file(dir.path(), "album.pdf", "keep me");
    let output = convert(
        &["--combine", "-o", pdf.to_str().unwrap(), "--overwrite"],
        &[&valid, &input],
    );
    assert_refused(&output, REFUSAL);
    assert_eq!(std::fs::read_to_string(&pdf).unwrap(), "keep me");
}

#[test]
fn a_whole_jpeg_still_converts_to_pdf_alone_and_combined() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = whole_jpeg(dir.path());
    let input = write_file(dir.path(), "whole-copy.jpg", &bytes);
    let alone = dir.path().join("alone.pdf");
    let output = convert(&["--to", "pdf", "-o", alone.to_str().unwrap()], &[&input]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(pdf_text(&alone).contains("/DCTDecode"));
    let combined = dir.path().join("combined.pdf");
    let output = convert(&["--combine", "-o", combined.to_str().unwrap()], &[&input]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(pdf_text(&combined).contains("/DCTDecode"));
}
