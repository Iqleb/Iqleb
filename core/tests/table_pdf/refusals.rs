use std::fmt::Write as _;

use iqleb_core::ConvertOptions;

use crate::common::write_file;

use super::support::{fixture, pdf_options};

fn refused(input: &std::path::Path, options: &ConvertOptions) -> String {
    let output = input.with_extension("pdf");
    std::fs::write(&output, b"kept").unwrap();
    let error = iqleb_core::convert(input, &output, options, |_| {})
        .unwrap_err()
        .to_string();
    assert_eq!(std::fs::read(&output).unwrap(), b"kept");
    error
}

#[test]
fn a_table_over_the_page_ceiling_is_refused_naming_the_ceiling() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::from("n\n");
    for row in 0..250_000 {
        let _ = writeln!(text, "{row}");
    }
    let input = write_file(dir.path(), "tall.csv", text);
    let error = refused(&input, &pdf_options());
    assert!(
        error.contains("it would hold more than 5,000 pages, the most Iqleb puts in one PDF"),
        "{error}"
    );
}

#[test]
fn a_row_taller_than_a_page_is_refused_whatever_its_column_is_called() {
    let dir = tempfile::tempdir().unwrap();
    let text = format!(
        "\"row 9 is taller than a page\",b\nshort,{}\n",
        "x".repeat(100_000)
    );
    let input = write_file(dir.path(), "tall-row.csv", text);
    let error = refused(&input, &pdf_options());
    assert!(
        error.contains("row 2 is taller than a page, and Iqleb never splits a row across pages"),
        "{error}"
    );
    assert!(!error.contains("row 9"), "{error}");
}

#[test]
fn a_cell_over_the_character_ceiling_is_refused_naming_its_row_and_column() {
    let dir = tempfile::tempdir().unwrap();
    let text = format!("a,b,c\n1,2,{}\n", "y".repeat(1_000_001));
    let input = write_file(dir.path(), "long-cell.csv", text);
    let error = refused(&input, &pdf_options());
    assert!(
        error.contains("the cell in row 2, column 3 holds more than 1,000,000 characters"),
        "{error}"
    );
}

#[test]
fn value_verification_is_refused_for_pdf_output() {
    let options = ConvertOptions {
        verify_values: true,
        ..pdf_options()
    };
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "a.csv", "a\n1\n");
    assert!(refused(&input, &options).contains("verification is not available for PDF output"));
}

#[test]
fn fail_on_loss_refuses_a_table_with_characters_that_have_no_glyph() {
    let options = ConvertOptions {
        fail_on_loss: true,
        ..pdf_options()
    };
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("missing.csv");
    std::fs::copy(fixture("missing-glyphs.csv"), &input).unwrap();
    assert!(refused(&input, &options).contains("missingGlyphs"));
    let input = write_file(dir.path(), "plain.csv", "a\n1\n");
    let output = input.with_extension("pdf");
    iqleb_core::convert(&input, &output, &options, |_| {}).unwrap();
}

#[test]
fn a_loss_note_from_the_export_is_reported_without_refusing_unless_asked() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "decimals.csv", "n\n0.12345678901234567890\n2\n");
    let output = input.with_extension("pdf");
    let report = iqleb_core::convert(&input, &output, &pdf_options(), |_| {}).unwrap();
    assert!(report
        .note_details
        .iter()
        .any(|detail| detail.kind == iqleb_core::NoteKind::DecimalPrecision));
    let strict = ConvertOptions {
        fail_on_loss: true,
        ..pdf_options()
    };
    assert!(refused(&input, &strict).contains("decimalPrecision"));
}
