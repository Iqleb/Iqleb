use crate::common::{convert_to, write_file};
use crate::support::{assert_all_deterministic, assert_deterministic, fixture, wide_csv};
use iqleb_core::OutputFormat;
use std::path::{Path, PathBuf};

fn markdown(dir: &Path) -> PathBuf {
    let picture = dir.join("dot.png");
    image::RgbImage::from_pixel(8, 8, image::Rgb([200, 30, 30]))
        .save(picture)
        .unwrap();
    write_file(
        dir,
        "report.md",
        "# Report\n\nText with a [link](https://example.com) and a note[^1].\n\n![dot](dot.png)\n\n## Lists\n\n- one\n  - two\n\n1. first\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n[^1]: The note.\n",
    )
}

fn document_is_deterministic(to: OutputFormat) {
    let dir = tempfile::tempdir().unwrap();
    let source = markdown(dir.path());
    let docx = convert_to(&source, OutputFormat::Docx);
    assert_all_deterministic(&[source, docx], to);
}

#[test]
fn docx_writer_is_deterministic() {
    let dir = tempfile::tempdir().unwrap();
    let source = markdown(dir.path());
    let pdf = convert_to(&wide_csv(dir.path()), OutputFormat::Pdf);
    assert_all_deterministic(&[source, pdf], OutputFormat::Docx);
}

#[test]
fn odt_writer_is_deterministic() {
    document_is_deterministic(OutputFormat::Odt);
}

#[test]
fn epub_writer_is_deterministic() {
    document_is_deterministic(OutputFormat::Epub);
}

#[test]
fn table_pdf_writer_is_deterministic() {
    let dir = tempfile::tempdir().unwrap();
    assert_deterministic(&wide_csv(dir.path()), OutputFormat::Pdf);
}

#[test]
fn image_pdf_writer_is_deterministic() {
    let dir = tempfile::tempdir().unwrap();
    markdown(dir.path());
    let picture = dir.path().join("dot.png");
    let jpeg = convert_to(&picture, OutputFormat::Jpeg);
    assert_all_deterministic(&[picture, jpeg], OutputFormat::Pdf);
}

#[test]
fn slide_pdf_writer_is_deterministic() {
    assert_deterministic(&fixture("pptx/powerpoint-shaped.pptx"), OutputFormat::Pdf);
}

#[test]
fn pptx_writer_is_deterministic() {
    let dir = tempfile::tempdir().unwrap();
    let pdf = convert_to(&wide_csv(dir.path()), OutputFormat::Pdf);
    assert_deterministic(&pdf, OutputFormat::Pptx);
}
