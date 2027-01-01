use iqleb_core::{NoteKind, OutputFormat, SheetSelector};

use super::support::{grid_content, read_sheets, to_format, to_xlsx, two_table_pdf, write_pages};

#[test]
fn csv_carries_the_same_cell_text_as_the_xlsx_sheet() {
    let directory = tempfile::tempdir().unwrap();
    let input = two_table_pdf(&directory);
    let (xlsx, workbook) = to_xlsx(&input);
    xlsx.expect("xlsx converts");
    let sheets = read_sheets(&workbook);
    let (report, output) = to_format(&input, OutputFormat::Csv, Some(SheetSelector::Index(1)));
    report.expect("csv converts");
    assert_eq!(sheets[1].name, "p2-t1");
    assert_eq!(
        std::fs::read_to_string(output).unwrap(),
        "c1,c2\nG,H\nI,J\nK,L\n"
    );
}

#[test]
fn a_table_is_selected_by_name() {
    let directory = tempfile::tempdir().unwrap();
    let input = two_table_pdf(&directory);
    let (report, output) = to_format(
        &input,
        OutputFormat::Tsv,
        Some(SheetSelector::Name("p2-t1".into())),
    );
    report.expect("tsv converts");
    assert_eq!(
        std::fs::read_to_string(output).unwrap(),
        "c1\tc2\nG\tH\nI\tJ\nK\tL\n"
    );
}

#[test]
fn the_first_table_is_written_by_default_and_the_report_says_others_exist() {
    let directory = tempfile::tempdir().unwrap();
    let input = two_table_pdf(&directory);
    let (report, output) = to_format(&input, OutputFormat::Csv, None);
    let report = report.expect("csv converts");
    assert_eq!(
        std::fs::read_to_string(output).unwrap(),
        "c1,c2\nA,B\nC,D\nE,F\n"
    );
    assert_eq!(report.note_details[0].kind, NoteKind::PdfTablesDetected);
    assert_eq!(report.note_details[0].columns, ["p1-t1"]);
    assert!(
        report.notes[0]
            .contains("of 2 detected (--table all writes one file per table on the command line)"),
        "{}",
        report.notes[0]
    );
}

#[test]
fn a_low_confidence_table_repeats_its_confidence_in_the_report() {
    let directory = tempfile::tempdir().unwrap();
    let input = write_pages(
        &directory,
        "short.pdf",
        "",
        &[grid_content(&[&["A", "B"], &["C", "D"]])],
    );
    let (report, _) = to_format(&input, OutputFormat::Json, None);
    let kinds: Vec<_> = report
        .expect("json converts")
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
}

#[test]
fn every_registered_format_writes_a_file() {
    let directory = tempfile::tempdir().unwrap();
    let input = two_table_pdf(&directory);
    for to in [
        OutputFormat::Psv,
        OutputFormat::Jsonl,
        OutputFormat::Parquet,
        OutputFormat::Arrow,
        OutputFormat::Ods,
    ] {
        let (report, output) = to_format(&input, to, None);
        report.unwrap_or_else(|error| panic!("{to:?}: {error}"));
        assert!(output.metadata().unwrap().len() > 0, "{to:?}");
    }
}

#[test]
fn delimited_text_is_not_a_registered_route() {
    let directory = tempfile::tempdir().unwrap();
    let input = two_table_pdf(&directory);
    let (report, _) = to_format(&input, OutputFormat::DelimitedText, None);
    assert!(report.is_err());
}

#[test]
fn the_table_listing_names_every_detected_table() {
    let directory = tempfile::tempdir().unwrap();
    let input = two_table_pdf(&directory);
    let names: Vec<_> = iqleb_core::sheets(&input)
        .unwrap()
        .into_iter()
        .map(|sheet| sheet.name)
        .collect();
    assert_eq!(names, ["p1-t1", "p2-t1"]);
}
