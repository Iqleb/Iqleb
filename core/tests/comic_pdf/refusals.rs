use std::io::Write;

use crate::common::dirs::names;
use iqleb_core::{ConversionCancellation, OnExisting};

use super::support::*;

fn refused(entries: &[(&str, &[u8])]) -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    let input = work(dir.path(), "book.cbz");
    cbz(&input, entries);
    let output = work(dir.path(), "book.pdf");
    let error = convert(&input, &output).unwrap_err();
    assert!(!output.exists());
    assert!(leftovers(dir.path()).is_empty());
    assert_eq!(names(dir.path()), ["book.cbz"]);
    (dir, error.to_string())
}

#[test]
fn an_archive_without_images_is_refused() {
    let (_dir, message) = refused(&[("notes.txt", b"hello"), ("ComicInfo.xml", b"<ComicInfo/>")]);
    assert!(message.contains("no page images"), "{message}");
}

#[test]
fn a_page_that_is_not_an_image_is_named_by_archive_and_page_number() {
    let (dir, message) = refused(&[("1.png", &png(2, 2)), ("2.png", b"not an image")]);
    let input = dir.path().join("book.cbz");
    assert!(!message.contains(".iqleb-comic-"), "{message}");
    assert!(
        message.contains(&format!("{} (page 2)", input.display())),
        "{message}"
    );
}

#[test]
fn a_traversal_name_is_refused() {
    let (_dir, message) = refused(&[("../evil.png", &png(2, 2)), ("1.png", &png(2, 2))]);
    assert!(message.contains("evil.png"), "{message}");
}

#[test]
fn decompression_ratio_abuse_is_refused_within_limits() {
    let dir = tempfile::tempdir().unwrap();
    let input = work(dir.path(), "bomb.cbz");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&input).unwrap());
    zip.start_file(
        "1.png",
        zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated),
    )
    .unwrap();
    zip.write_all(&vec![0_u8; 64 << 20]).unwrap();
    zip.finish().unwrap();
    let output = work(dir.path(), "bomb.pdf");
    let error = convert(&input, &output).unwrap_err();
    assert!(!output.exists());
    assert!(leftovers(dir.path()).is_empty());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1, "{error}");
}

#[test]
fn a_cancelled_conversion_leaves_no_output_and_no_spool() {
    let dir = tempfile::tempdir().unwrap();
    let input = work(dir.path(), "book.cbz");
    cbz(&input, &[("1.png", &png(4, 4))]);
    let output = work(dir.path(), "book.pdf");
    let cancellation = ConversionCancellation::new();
    cancellation.cancel();
    let error = iqleb_core::convert_on_existing(
        &input,
        &output,
        &pdf_options(),
        OnExisting::Replace,
        &cancellation,
        |_| {},
    )
    .unwrap_err();
    assert_eq!(error.kind(), "cancelled");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn an_existing_output_is_kept_when_the_archive_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let input = work(dir.path(), "book.cbz");
    cbz(&input, &[("notes.txt", b"hello")]);
    let output = work(dir.path(), "book.pdf");
    std::fs::write(&output, b"keep").unwrap();
    assert!(convert(&input, &output).is_err());
    assert_eq!(std::fs::read(&output).unwrap(), b"keep");
}

#[test]
fn only_pdf_is_an_output() {
    let dir = tempfile::tempdir().unwrap();
    let input = work(dir.path(), "book.cbz");
    cbz(&input, &[("1.png", &png(4, 4))]);
    let mut options = pdf_options();
    options.to = iqleb_core::OutputFormat::Zip;
    let error =
        iqleb_core::convert(&input, &work(dir.path(), "x.zip"), &options, |_| {}).unwrap_err();
    assert_eq!(error.kind(), "unsupported-conversion");
}
