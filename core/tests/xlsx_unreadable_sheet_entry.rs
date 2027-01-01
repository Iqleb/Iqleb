use crate::common;
use crate::common::csv_text::sheet_csv;

use iqleb_core::{inspect, SheetSelector};
use std::io::Write;
use std::path::{Path, PathBuf};

const DATA_CSV: &str = "month,sales\nJan,10\nFeb,20\n";
const SHEET_XML: &str = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>month</t></is></c><c r="B1" t="inlineStr"><is><t>sales</t></is></c></row><row r="2"><c r="A2" t="inlineStr"><is><t>Jan</t></is></c><c r="B2"><v>10</v></c></row><row r="3"><c r="A3" t="inlineStr"><is><t>Feb</t></is></c><c r="B3"><v>20</v></c></row></sheetData></worksheet>"#;

fn write_book(dir: &Path, sheets: &[(&str, &str)], relationships: &[(&str, &str)]) -> PathBuf {
    let listed: String = sheets
        .iter()
        .enumerate()
        .map(|(i, (name, rid))| {
            let attribute = if *rid == "-" {
                String::new()
            } else {
                format!(r#" r:id="{rid}""#)
            };
            format!(r#"<sheet name="{name}" sheetId="{}"{attribute}/>"#, i + 1)
        })
        .collect();
    let rels: String = relationships
        .iter()
        .map(|(id, target)| {
            let kind = if target.starts_with("chartsheets/") {
                "chartsheet"
            } else {
                "worksheet"
            };
            let end = if id.starts_with("open") {
                "></Relationship>"
            } else {
                "/>"
            };
            format!(r#"<Relationship Id="{id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}" Target="{target}"{end}"#)
        })
        .collect();
    let path = dir.join("book.xlsx");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    let mut parts = vec![
        (
            "_rels/.rels".to_string(),
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#.to_string(),
        ),
        (
            "xl/workbook.xml".to_string(),
            format!(r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets>{listed}</sheets></workbook>"#),
        ),
        (
            "xl/_rels/workbook.xml.rels".to_string(),
            format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rels}</Relationships>"#),
        ),
    ];
    for part in [
        "xl/worksheets/sheet1.xml",
        "xl/worksheets/sheet 2.xml",
        "xl/worksheets/sheet2.xml",
        "xl/worksheets/literal%41.xml",
    ] {
        parts.push((part.to_string(), SHEET_XML.to_string()));
    }
    for (name, body) in parts {
        zip.start_file(name, options).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    path
}

fn listed(book: &Path) -> Vec<String> {
    let sheets = iqleb_core::sheets(book).unwrap();
    sheets.into_iter().map(|sheet| sheet.name).collect()
}

type Entry = (
    &'static str,
    &'static str,
    Vec<(&'static str, &'static str)>,
);

fn unreadable_entries() -> [Entry; 3] {
    [
        ("Module", "", vec![("rId1", "worksheets/sheet1.xml")]),
        ("Module", "rId9", vec![("rId1", "worksheets/sheet1.xml")]),
        (
            "Module",
            "rId2",
            vec![
                ("rId1", "worksheets/sheet1.xml"),
                ("rId2", "worksheets/missing.xml"),
            ],
        ),
    ]
}

#[test]
fn an_entry_with_no_readable_part_is_skipped_and_the_other_sheets_convert() {
    for (name, rid, relationships) in unreadable_entries() {
        for leading in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let mut sheets = vec![("Sheet1", "rId1")];
            sheets.insert(if leading { 0 } else { 1 }, (name, rid));
            let book = write_book(dir.path(), &sheets, &relationships);
            let label = format!("{rid:?} leading={leading}");
            assert_eq!(sheet_csv(&book, None).unwrap(), DATA_CSV, "{label}");
            let by_name = sheet_csv(&book, Some(SheetSelector::Name("Sheet1".into())));
            assert_eq!(by_name.unwrap(), DATA_CSV, "{label}");
            let by_index = sheet_csv(&book, Some(SheetSelector::Index(0)));
            assert_eq!(by_index.unwrap(), DATA_CSV, "{label}");
            let info = inspect(&book, None).unwrap();
            assert_eq!(info.sheet_names, ["Sheet1"], "{label}");
            assert_eq!(common::schema_of(&info).len(), 2, "{label}");
            let skipped = sheet_csv(&book, Some(SheetSelector::Name("Module".into())));
            assert_eq!(skipped.unwrap_err().kind(), "sheet-not-found", "{label}");
        }
    }
}

#[test]
fn a_workbook_of_only_unreadable_entries_is_refused_naming_the_first() {
    for (_, rid, relationships) in unreadable_entries() {
        let dir = tempfile::tempdir().unwrap();
        let book = write_book(
            dir.path(),
            &[("Module", rid), ("Other", "")],
            &relationships[1..],
        );
        let error = sheet_csv(&book, None).unwrap_err();
        assert_eq!(error.kind(), "invalid-data", "{rid:?}: {error}");
        let reason = match rid {
            "" => "its relationship ID is empty",
            "rId9" => "relationship rId9 does not exist",
            _ => "relationship rId2 names the missing part xl/worksheets/missing.xml",
        };
        let expected = format!("sheet 'Module' has no part to read: {reason}");
        assert!(error.to_string().ends_with(&expected), "{rid:?}: {error}");
    }
}

#[test]
fn a_chart_sheet_keeps_its_index_when_its_part_is_not_in_the_package() {
    let dir = tempfile::tempdir().unwrap();
    let book = write_book(
        dir.path(),
        &[("Chart1", "rId2"), ("Sheet1", "rId1")],
        &[
            ("rId1", "worksheets/sheet1.xml"),
            ("rId2", "chartsheets/sheet1.xml"),
        ],
    );
    assert_eq!(listed(&book), ["Chart1", "Sheet1"]);
    assert_eq!(
        sheet_csv(&book, Some(SheetSelector::Index(1))).unwrap(),
        DATA_CSV
    );
}

#[test]
fn an_entry_without_a_relationship_attribute_is_still_refused() {
    let dir = tempfile::tempdir().unwrap();
    let book = write_book(
        dir.path(),
        &[("Sheet1", "rId1"), ("Module", "-")],
        &[("rId1", "worksheets/sheet1.xml")],
    );
    let error = sheet_csv(&book, None).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("sheet is missing a name or relationship ID"),
        "{error}"
    );
}

#[test]
fn an_entry_without_a_name_is_still_refused() {
    let dir = tempfile::tempdir().unwrap();
    let book = write_book(
        dir.path(),
        &[("", "rId1")],
        &[("rId1", "worksheets/sheet1.xml")],
    );
    let error = sheet_csv(&book, None).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("sheet is missing a name or relationship ID"),
        "{error}"
    );
}

#[test]
fn a_target_that_leaves_the_package_keeps_its_entry_listed() {
    let dir = tempfile::tempdir().unwrap();
    let book = write_book(
        dir.path(),
        &[("Sheet1", "rId1"), ("Escaping", "rId2")],
        &[
            ("rId1", "worksheets/sheet1.xml"),
            ("rId2", "../../outside.xml"),
        ],
    );
    assert_eq!(listed(&book), ["Sheet1", "Escaping"]);
}

#[test]
fn a_target_spelled_differently_from_its_part_keeps_its_entry_listed() {
    for target in [
        "worksheets/sheet%202.xml",
        "worksheets/sheet%32.xml",
        "worksheets\\sheet2.xml",
        "worksheets/Sheet2.xml",
        "worksheets/literal%41.xml",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let book = write_book(
            dir.path(),
            &[("Sheet1", "rId1"), ("Spelled", "rId2")],
            &[("rId1", "worksheets/sheet1.xml"), ("rId2", target)],
        );
        assert_eq!(listed(&book), ["Sheet1", "Spelled"], "{target}");
    }
}

#[test]
fn a_target_with_no_spelling_that_resolves_is_skipped() {
    for target in [
        "worksheets/sheet%2.xml",
        "worksheets/sheet%ZZ.xml",
        "worksheets\\nope.xml",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let book = write_book(
            dir.path(),
            &[("Sheet1", "rId1"), ("Gone", "rId2")],
            &[("rId1", "worksheets/sheet1.xml"), ("rId2", target)],
        );
        assert_eq!(listed(&book), ["Sheet1"], "{target}");
    }
}

#[test]
fn an_id_that_only_prefixes_another_relationship_id_is_unknown() {
    let dir = tempfile::tempdir().unwrap();
    let book = write_book(
        dir.path(),
        &[("Sheet1", "rId2"), ("Module", "rId1")],
        &[
            ("rId2", "worksheets/sheet1.xml"),
            ("rId1000", "worksheets/sheet2.xml"),
        ],
    );
    assert_eq!(listed(&book), ["Sheet1"]);
}

#[test]
fn an_entry_with_a_duplicated_relationship_id_stays_listed() {
    let dir = tempfile::tempdir().unwrap();
    let book = write_book(
        dir.path(),
        &[("Sheet1", "rId1"), ("Twice", "rId2")],
        &[
            ("rId1", "worksheets/sheet1.xml"),
            ("rId2", "worksheets/sheet2.xml"),
            ("rId2", "worksheets/other.xml"),
        ],
    );
    assert_eq!(listed(&book), ["Sheet1", "Twice"]);
}

#[test]
fn a_workbook_with_no_relationships_is_refused_naming_the_entry() {
    let dir = tempfile::tempdir().unwrap();
    let book = write_book(dir.path(), &[("Sheet1", "rId1")], &[]);
    let error = sheet_csv(&book, None).unwrap_err();
    assert_eq!(error.kind(), "invalid-data", "{error}");
    let expected = "sheet 'Sheet1' has no part to read: relationship rId1 does not exist";
    assert!(error.to_string().ends_with(expected), "{error}");
}

#[test]
fn a_duplicated_relationship_written_with_an_end_tag_is_known() {
    let dir = tempfile::tempdir().unwrap();
    let book = write_book(
        dir.path(),
        &[("Sheet1", "rId1"), ("Open", "open1")],
        &[
            ("rId1", "worksheets/sheet1.xml"),
            ("open1", "worksheets/sheet2.xml"),
            ("open1", "worksheets/other.xml"),
        ],
    );
    assert_eq!(listed(&book), ["Sheet1", "Open"]);
}
