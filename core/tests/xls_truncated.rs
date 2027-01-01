use crate::common::cut_file::assert_cut_is_seen;
use crate::common::parallel;
use iqleb_core::{convert, ConvertOptions, OutputFormat};
use std::path::Path;

#[test]
fn every_cut_of_a_workbook_converts_or_is_refused_by_name() {
    let bytes = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/xls/truncatable.xls"),
    )
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let book = dir.path().join("book.xls");
    let output = dir.path().join("book.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let refused = parallel::in_processes(
        "xls_truncated::every_cut_of_a_workbook_converts_or_is_refused_by_name",
        1..bytes.len(),
        |cuts| {
            let mut refused = 0;
            for cut in cuts {
                std::fs::write(&book, &bytes[..cut]).unwrap();
                if let Err(error) = convert(&book, &output, &options, |_| {}) {
                    let message = error.to_string();
                    assert!(message.contains("book.xls"), "cut {cut}: {message}");
                    assert!(!message.contains("internal error"), "cut {cut}: {message}");
                    refused += 1;
                } else {
                    assert_cut_is_seen("xls", &bytes, cut, false);
                }
            }
            refused
        },
    );
    assert!(refused.is_none_or(|refused| refused > bytes.len() / 2));
}

#[test]
fn a_workbook_cut_inside_its_directory_is_refused_as_a_damaged_container() {
    let bytes = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/xls/truncatable.xls"),
    )
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let book = dir.path().join("book.xls");
    std::fs::write(&book, &bytes[..870]).unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let error = convert(&book, &dir.path().join("book.csv"), &options, |_| {}).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("expected XLS: its FAT sectors cannot be read"),
        "{error}"
    );
}
