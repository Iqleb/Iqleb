use crate::common::options::options_for;
use std::fs;

use iqleb_core::{
    check_published, output_check, ConvertOptions, InputFormat, OutputCheck, OutputFormat,
};

#[test]
fn each_route_names_the_check_it_has() {
    assert_eq!(
        output_check(InputFormat::Csv, OutputFormat::Parquet),
        Some(OutputCheck::Counts)
    );
    assert_eq!(
        output_check(InputFormat::Png, OutputFormat::Jpeg),
        Some(OutputCheck::Pixels)
    );
    assert_eq!(output_check(InputFormat::Png, OutputFormat::Pdf), None);
    assert_eq!(
        output_check(InputFormat::Markdown, OutputFormat::Docx),
        Some(OutputCheck::Structure)
    );
    assert_eq!(
        output_check(InputFormat::Docx, OutputFormat::Markdown),
        Some(OutputCheck::Structure)
    );
    assert_eq!(output_check(InputFormat::Csv, OutputFormat::Markdown), None);
}

#[test]
fn a_published_table_is_read_back_and_a_wrong_row_count_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.csv");
    let output = dir.path().join("out.csv");
    fs::write(&input, "town\nHoms\nAleppo\n").unwrap();
    fs::write(&output, "town\nHoms\nAleppo\n").unwrap();
    let options = options_for(OutputFormat::Csv);
    check_published(&input, &output, InputFormat::Csv, &options, 2).unwrap();
    let error = check_published(&input, &output, InputFormat::Csv, &options, 3).unwrap_err();
    assert_eq!(error.kind(), "verify-mismatch");
}

#[test]
fn a_route_the_engine_already_checked_is_not_read_back() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        verify_values: true,
        ..ConvertOptions::default()
    };
    check_published(&missing, &missing, InputFormat::Csv, &options, 2).unwrap();
}

#[test]
fn a_picture_or_a_structurally_checked_document_is_not_read_back() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing");
    let picture = options_for(OutputFormat::Bmp);
    let document = ConvertOptions {
        to: OutputFormat::Docx,
        verify_structure: true,
        ..ConvertOptions::default()
    };
    check_published(&missing, &missing, InputFormat::Png, &picture, 2).unwrap();
    check_published(&missing, &missing, InputFormat::Markdown, &document, 2).unwrap();
}
