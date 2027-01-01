use std::cell::Cell;
use std::path::PathBuf;

use super::{assert_pdf_written, convert_checked, with_temp_file};
use crate::format::OutputFormat;
use crate::ConvertOptions;

fn png_seed() -> Vec<u8> {
    std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fuzz/corpus/image_decode/png_4x4"),
    )
    .expect("read the png_4x4 seed")
}

#[test]
fn convert_checked_runs_the_check_on_the_written_output() {
    let checked = Cell::new(false);
    let options = ConvertOptions {
        to: OutputFormat::Pdf,
        ..ConvertOptions::default()
    };
    with_temp_file(&png_seed(), "png", |input| {
        convert_checked(input, &options, |output| {
            assert_pdf_written(output);
            checked.set(true);
        })
    })
    .expect("the png seed converts to PDF");
    assert!(checked.get());
}

#[test]
#[should_panic(expected = "image_pdf wrote no PDF")]
fn assert_pdf_written_refuses_an_output_without_the_pdf_header() {
    let dir = tempfile::tempdir().expect("create temp directory");
    let output = dir.path().join("output.pdf");
    std::fs::write(&output, b"PNG not a PDF").expect("write a non-PDF output");
    assert_pdf_written(&output);
}
