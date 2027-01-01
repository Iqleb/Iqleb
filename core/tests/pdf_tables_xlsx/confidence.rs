use iqleb_core::NoteKind;

use super::support::{grid_content, read_sheets, to_xlsx, write_grid_pdf, write_pages};

#[test]
fn a_two_row_table_is_written_and_flagged_low_confidence() {
    let directory = tempfile::tempdir().unwrap();
    let input = write_grid_pdf(&directory, "two-rows.pdf", &[&["A", "B"], &["C", "D"]]);
    let (report, output) = to_xlsx(&input);
    let report = report.expect("a low-confidence table is still written");
    assert_eq!(read_sheets(&output).len(), 1);
    let kinds: Vec<_> = report
        .note_details
        .iter()
        .map(|detail| detail.kind)
        .collect();
    assert_eq!(
        kinds,
        [
            NoteKind::PdfTablesDetected,
            NoteKind::PdfTablesLowConfidence
        ]
    );
    assert_eq!(report.note_details[1].columns, ["p1-t1"]);
    assert!(
        report.notes[1].contains("two rows are too few"),
        "{}",
        report.notes[1]
    );
}

#[test]
fn a_table_of_three_rows_is_high_confidence_and_flags_nothing() {
    let directory = tempfile::tempdir().unwrap();
    let input = write_grid_pdf(
        &directory,
        "three-rows.pdf",
        &[&["A", "B"], &["C", "D"], &["E", "F"]],
    );
    let (report, _) = to_xlsx(&input);
    let report = report.expect("converts");
    assert_eq!(report.note_details.len(), 1);
    assert_eq!(report.note_details[0].kind, NoteKind::PdfTablesDetected);
}

#[test]
fn a_rotated_page_is_flagged_low_confidence_even_with_many_rows() {
    let directory = tempfile::tempdir().unwrap();
    let content = grid_content(&[&["A", "B"], &["C", "D"], &["E", "F"], &["G", "H"]]);
    let input = write_pages(&directory, "rotated.pdf", "/Rotate 90", &[content]);
    let (report, _) = to_xlsx(&input);
    let report = report.expect("converts");
    let low = report
        .note_details
        .iter()
        .position(|detail| detail.kind == NoteKind::PdfTablesLowConfidence)
        .expect("flagged");
    assert!(
        report.notes[low].contains("rotated"),
        "{}",
        report.notes[low]
    );
}

#[test]
fn low_confidence_does_not_trip_fail_on_loss() {
    use iqleb_core::{convert, ConvertOptions, OutputFormat};
    let directory = tempfile::tempdir().unwrap();
    let input = write_grid_pdf(&directory, "strict.pdf", &[&["A", "B"], &["C", "D"]]);
    let options = ConvertOptions {
        to: OutputFormat::Xlsx,
        fail_on_loss: true,
        ..Default::default()
    };
    convert(
        &input,
        &directory.path().join("strict.xlsx"),
        &options,
        |_| {},
    )
    .expect("the flag is a caution, not a loss");
}
