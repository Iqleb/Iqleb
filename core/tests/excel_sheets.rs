use iqleb_core::{convert, inspect, ConvertOptions, IqlebError, SheetSelector};
use rust_xlsxwriter::{Format, Workbook};
use std::path::{Path, PathBuf};

fn build_two_sheet_workbook(dir: &Path) -> PathBuf {
    let path = dir.join("book.xlsx");
    let mut workbook = Workbook::new();

    let sheet = workbook.add_worksheet().set_name("people").unwrap();
    sheet.write_string(0, 0, "id").unwrap();
    sheet.write_string(0, 1, "score").unwrap();
    sheet.write_string(0, 2, "seen").unwrap();
    for row in 0..3u32 {
        sheet.write_number(row + 1, 0, (row + 1) as f64).unwrap();
        sheet.write_number(row + 1, 1, (row as f64) + 0.5).unwrap();
        let dt = chrono::NaiveDate::from_ymd_opt(2024, 1, row + 1)
            .unwrap()
            .and_hms_opt(8, 30, 0)
            .unwrap();
        let ts_format = Format::new().set_num_format("yyyy-mm-dd hh:mm:ss");
        sheet
            .write_datetime_with_format(row + 1, 2, dt, &ts_format)
            .unwrap();
    }

    let notes = workbook.add_worksheet().set_name("notes").unwrap();
    notes.write_string(0, 0, "note").unwrap();
    notes.write_string(1, 0, "hello").unwrap();

    workbook.save(&path).unwrap();
    path
}

#[test]
fn first_sheet_is_default_and_types_unify() {
    let dir = tempfile::tempdir().unwrap();
    let book = build_two_sheet_workbook(dir.path());
    let info = inspect(&book, None).unwrap();
    assert_eq!(info.sheet_names, vec!["people", "notes"]);
    assert_eq!(info.row_count, Some(3));
    assert_eq!(info.columns[0].ui_type.to_string(), "integer");
    assert_eq!(info.columns[1].ui_type.to_string(), "float");
    assert_eq!(info.columns[2].ui_type.to_string(), "timestamp");
}

#[test]
fn sheet_selection_by_name_and_index() {
    let dir = tempfile::tempdir().unwrap();
    let book = build_two_sheet_workbook(dir.path());

    let by_name = inspect(&book, Some(&SheetSelector::Name("notes".into()))).unwrap();
    assert_eq!(by_name.columns[0].name, "note");
    assert_eq!(by_name.row_count, Some(1));

    let by_index = inspect(&book, Some(&SheetSelector::Index(1))).unwrap();
    assert_eq!(by_index.columns[0].name, "note");

    let missing = inspect(&book, Some(&SheetSelector::Name("nope".into()))).unwrap_err();
    match &missing {
        IqlebError::SheetNotFound { available, .. } => {
            assert!(available.contains("people") && available.contains("notes"))
        }
        other => panic!("expected SheetNotFound, got {other}"),
    }

    let out_of_range = inspect(&book, Some(&SheetSelector::Index(5))).unwrap_err();
    assert!(matches!(
        out_of_range,
        IqlebError::SheetIndexOutOfRange { index: 5, count: 2 }
    ));
}

#[test]
fn xlsx_xml_escaped_sheet_names_are_public_names_and_selectable() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("escaped.xlsx");
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet().set_name("R&D").unwrap();
    sheet.write_string(0, 0, "id").unwrap();
    sheet.write_number(1, 0, 7.0).unwrap();
    let sheet = workbook.add_worksheet().set_name("&amp;").unwrap();
    sheet.write_string(0, 0, "id").unwrap();
    sheet.write_number(1, 0, 8.0).unwrap();
    workbook.save(&path).unwrap();

    assert_eq!(iqleb_core::sheet_names(&path).unwrap(), ["R&D", "&amp;"]);
    for selector in [
        None,
        Some(SheetSelector::Index(0)),
        Some(SheetSelector::Name("R&D".into())),
    ] {
        let info = inspect(&path, selector.as_ref()).unwrap();
        assert_eq!(info.sheet_names, ["R&D", "&amp;"]);
        assert_eq!(info.sample[0][0].as_deref(), Some("7"));
    }
    for selector in [SheetSelector::Index(1), SheetSelector::Name("&amp;".into())] {
        let info = inspect(&path, Some(&selector)).unwrap();
        assert_eq!(info.sample[0][0].as_deref(), Some("8"));
    }
    let missing = inspect(&path, Some(&SheetSelector::Name("R&amp;D".into()))).unwrap_err();
    match missing {
        IqlebError::SheetNotFound { available, .. } => assert_eq!(available, "R&D, &amp;"),
        other => panic!("expected SheetNotFound, got {other}"),
    }
}

#[test]
fn excel_converts_through_selected_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let book = build_two_sheet_workbook(dir.path());
    let output = dir.path().join("notes.parquet");
    let options = ConvertOptions {
        sheet: Some(SheetSelector::Name("notes".into())),
        ..Default::default()
    };
    let report = convert(&book, &output, &options, |_| {}).unwrap();
    assert_eq!(report.rows, 1);
}

#[test]
fn duplicate_excel_headers_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dup.xlsx");
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.write_string(0, 0, "x").unwrap();
    sheet.write_string(0, 1, "x").unwrap();
    sheet.write_number(1, 0, 1.0).unwrap();
    sheet.write_number(1, 1, 2.0).unwrap();
    workbook.save(&path).unwrap();

    let err = inspect(&path, None).unwrap_err();
    assert!(matches!(err, IqlebError::DuplicateColumn { .. }));
}

#[test]
fn a_value_that_is_exactly_a_sheet_name_selects_that_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("digits.xlsx");
    let names = ["03", "007", "+1", "-1", " 1", "1 ", "3", "plain"];
    let mut workbook = Workbook::new();
    for name in names {
        let sheet = workbook.add_worksheet().set_name(name).unwrap();
        sheet.write_string(0, 0, "v").unwrap();
        sheet.write_string(1, 0, name).unwrap();
    }
    workbook.save(&path).unwrap();

    for name in names {
        let selector = name.parse::<SheetSelector>().unwrap();
        let info = inspect(&path, Some(&selector)).unwrap();
        assert_eq!(info.inspected_sheet.as_deref(), Some(name), "{name:?}");
    }
}

#[test]
fn a_digit_value_that_is_not_a_sheet_name_stays_an_index() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("digits.xlsx");
    let mut workbook = Workbook::new();
    for name in ["03", "b", "c", "d"] {
        workbook
            .add_worksheet()
            .set_name(name)
            .unwrap()
            .write_string(0, 0, "v")
            .unwrap();
    }
    workbook.save(&path).unwrap();

    let by_index = inspect(&path, Some(&"3".parse().unwrap())).unwrap();
    assert_eq!(by_index.inspected_sheet.as_deref(), Some("d"));
    let by_padded = inspect(&path, Some(&"003".parse().unwrap())).unwrap();
    assert_eq!(by_padded.inspected_sheet.as_deref(), Some("d"));
    let err = inspect(&path, Some(&"07".parse().unwrap())).unwrap_err();
    assert!(matches!(
        err,
        IqlebError::SheetIndexOutOfRange { index: 7, count: 4 }
    ));
}

#[test]
fn a_missing_sheet_in_a_four_thousand_sheet_workbook_names_three_and_counts_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("many.xlsx");
    let mut workbook = Workbook::new();
    for i in 0..4000 {
        workbook
            .add_worksheet()
            .set_name(format!("Sheet{i:05}_{}", "x".repeat(20)))
            .unwrap();
    }
    workbook.save(&path).unwrap();

    let missing = inspect(&path, Some(&SheetSelector::Name("nope".into()))).unwrap_err();
    assert_eq!(
        missing.to_string(),
        format!(
            "Sheet 'nope' not found. This workbook contains: Sheet00000_{x}, Sheet00001_{x}, Sheet00002_{x} and 3997 more ('iqleb inspect <file> --list-sheets' lists them all on the command line).",
            x = "x".repeat(20)
        )
    );
    match missing {
        IqlebError::SheetNotFound { available, .. } => assert!(available.len() < 300),
        other => panic!("expected SheetNotFound, got {other}"),
    }
}
