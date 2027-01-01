use std::path::{Path, PathBuf};

use iqleb_core::{ConversionCancellation, ConvertOptions, NoteKind, OutputFormat, SheetSelector};

use super::support::extract;
use super::workbooks::{grid, ods, sheet_xml, xls, xlsx, xlsx_from, Grid, Mark};

type Writer = fn(&Path, &str, &[(&str, Mark, &Grid)]) -> PathBuf;

const WRITERS: [(Writer, &str); 3] = [(xlsx, "book.xlsx"), (ods, "book.ods"), (xls, "book.xls")];

fn all_sheets() -> ConvertOptions {
    ConvertOptions {
        to: OutputFormat::Pdf,
        sheet: Some(SheetSelector::All),
        fail_on_loss: true,
        ..ConvertOptions::default()
    }
}

#[test]
fn blank_sheets_are_left_out_of_one_pdf_and_named() {
    let (filled, blank) = (grid(2, 3), Grid::new());
    for (write, name) in WRITERS {
        for at in 0..3 {
            let mut sheets = vec![
                ("Data", Mark::Absent, &filled),
                ("More", Mark::Absent, &filled),
            ];
            sheets.insert(at, ("Void", Mark::Absent, &blank));
            let dir = tempfile::tempdir().unwrap();
            let input = write(dir.path(), name, &sheets);
            let output = dir.path().join("out.pdf");
            let report = iqleb_core::convert(&input, &output, &all_sheets(), |_| {}).unwrap();
            let pages = extract(&output).pages;
            let headings: Vec<&str> = pages.iter().map(|page| page[0].as_str()).collect();
            assert_eq!(headings, ["Data", "More"], "{name}, blank at {at}");
            assert_eq!(
                report.notes,
                ["Left out 1 sheet that holds no values: 'Void'."],
                "{name}, blank at {at}"
            );
            let estimate = iqleb_core::estimate_table_pdf_pages(
                &input,
                &all_sheets(),
                &ConversionCancellation::new(),
            );
            assert_eq!(estimate.unwrap(), 2, "{name}, blank at {at}");
        }
    }
}

#[test]
fn several_blank_sheets_share_one_note() {
    let (filled, blank) = (grid(2, 3), Grid::new());
    let dir = tempfile::tempdir().unwrap();
    let input = xlsx(
        dir.path(),
        "book.xlsx",
        &[
            ("One", Mark::Absent, &blank),
            ("Data", Mark::Absent, &filled),
            ("Two", Mark::Absent, &blank),
        ],
    );
    let output = dir.path().join("out.pdf");
    let report = iqleb_core::convert(&input, &output, &all_sheets(), |_| {}).unwrap();
    assert_eq!(
        report.notes,
        ["Left out 2 sheets that hold no values: 'One', 'Two'."]
    );
    let detail = &report.note_details[0];
    assert_eq!(detail.kind, NoteKind::EmptySheetsSkipped);
    assert_eq!(
        (detail.columns.as_slice(), detail.count),
        (["One".to_string(), "Two".to_string()].as_slice(), Some(2))
    );
}

#[test]
fn a_workbook_of_blank_sheets_is_still_refused() {
    let blank = Grid::new();
    for (write, name) in WRITERS {
        let dir = tempfile::tempdir().unwrap();
        let input = write(
            dir.path(),
            name,
            &[("One", Mark::Absent, &blank), ("Two", Mark::Absent, &blank)],
        );
        let output = dir.path().join("out.pdf");
        let error = iqleb_core::convert(&input, &output, &all_sheets(), |_| {}).unwrap_err();
        assert!(
            error.to_string().ends_with("sheet 'One' is empty."),
            "{error}"
        );
        assert!(!output.exists());
    }
}

#[test]
fn a_blank_sheet_chosen_by_name_is_still_refused() {
    let (filled, blank) = (grid(2, 3), Grid::new());
    let dir = tempfile::tempdir().unwrap();
    let input = xlsx(
        dir.path(),
        "book.xlsx",
        &[
            ("Data", Mark::Absent, &filled),
            ("Void", Mark::Absent, &blank),
        ],
    );
    let output = dir.path().join("out.pdf");
    let options = ConvertOptions {
        sheet: Some(SheetSelector::Name("Void".to_string())),
        ..all_sheets()
    };
    let error = iqleb_core::convert(&input, &output, &options, |_| {}).unwrap_err();
    assert!(
        error.to_string().ends_with("sheet 'Void' is empty."),
        "{error}"
    );
    assert!(!output.exists());
}

fn beside_data(dir: &Path, xml: &str) -> PathBuf {
    let sheets = [
        ("Data", sheet_xml(&grid(2, 3), "")),
        ("Other", xml.to_string()),
    ];
    xlsx_from(dir, "book.xlsx", &sheets)
}

#[test]
fn a_sheet_of_error_cells_counts_as_a_sheet_without_values() {
    let dir = tempfile::tempdir().unwrap();
    let input = beside_data(
        dir.path(),
        r##"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="e"><v>#N/A</v></c></row></sheetData></worksheet>"##,
    );
    let output = dir.path().join("out.pdf");
    let report = iqleb_core::convert(&input, &output, &all_sheets(), |_| {}).unwrap();
    assert_eq!(
        report.notes,
        ["Left out 1 sheet that holds no values: 'Other'."]
    );
}

#[test]
fn a_damaged_sheet_still_fails_the_whole_pdf() {
    let dir = tempfile::tempdir().unwrap();
    let input = beside_data(
        dir.path(),
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1"><v>1</v>"#,
    );
    let output = dir.path().join("out.pdf");
    let error = iqleb_core::convert(&input, &output, &all_sheets(), |_| {}).unwrap_err();
    assert_eq!(error.kind(), "invalid-data", "{error}");
    assert!(!output.exists());
}
