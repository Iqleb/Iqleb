use super::support::*;
use std::path::{Path, PathBuf};

fn write_workbook_with_sheet_target(
    dir: &Path,
    name: &str,
    target: &str,
    sheet_rows: &str,
) -> PathBuf {
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    let path = dir.join(format!("{name}.xlsx"));
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="{target}"/></Relationships>"#
    );
    let sheet = format!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>{sheet_rows}</sheetData></worksheet>"#
    );
    let parts = [
        (
            "_rels/.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#,
        ),
        ("xl/workbook.xml", WORKBOOK_WITH_ONE_SHEET),
        ("xl/_rels/workbook.xml.rels", rels.as_str()),
        ("xl/worksheets/sheet1.xml", sheet.as_str()),
    ];
    for (entry, body) in parts {
        zip.start_file(entry, opts).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    path
}

const ID_NAME_ROWS: &str = r#"<row r="1"><c r="A1" t="inlineStr"><is><t>id</t></is></c><c r="B1" t="inlineStr"><is><t>name</t></is></c></row><row r="2"><c r="A2"><v>1</v></c><c r="B2" t="inlineStr"><is><t>a</t></is></c></row>"#;

#[test]
fn a_worksheet_target_with_dot_segments_converts_like_a_plain_one() {
    let dir = tempfile::tempdir().unwrap();
    for (index, target) in [
        "worksheets/sheet1.xml",
        "/xl/worksheets/sheet1.xml",
        "./worksheets/sheet1.xml",
        "../xl/worksheets/sheet1.xml",
        "worksheets/./sheet1.xml",
        "worksheets/../worksheets/sheet1.xml",
        "/xl/../xl/worksheets/sheet1.xml",
    ]
    .into_iter()
    .enumerate()
    {
        let book = write_workbook_with_sheet_target(
            dir.path(),
            &format!("target{index}"),
            target,
            ID_NAME_ROWS,
        );
        assert_eq!(
            convert_to_csv_result(&book).unwrap().replace("\r\n", "\n"),
            "id,name\n1,a\n",
            "{target}"
        );
    }
}

#[test]
fn a_worksheet_target_that_leaves_the_package_is_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    for (index, target) in ["../../etc/x", "../../../x", "/../x"]
        .into_iter()
        .enumerate()
    {
        let book = write_workbook_with_sheet_target(
            dir.path(),
            &format!("escape{index}"),
            target,
            ID_NAME_ROWS,
        );
        let error = convert_to_csv_result(&book).unwrap_err();
        assert_eq!(error.kind(), "read-failed", "{target}");
        let message = error.to_string();
        assert!(message.contains(target), "{message}");
        assert!(message.contains("rId1"), "{message}");
        assert!(!message.contains("specified file"), "{message}");
    }
}

#[test]
fn a_worksheet_target_that_names_a_missing_part_is_refused_with_the_part_name() {
    let dir = tempfile::tempdir().unwrap();
    let book = write_workbook_with_sheet_target(
        dir.path(),
        "missing",
        "../xl/worksheets/nope.xml",
        ID_NAME_ROWS,
    );
    let error = convert_to_csv_result(&book).unwrap_err();
    assert_eq!(error.kind(), "invalid-data");
    let message = error.to_string();
    assert!(message.contains("xl/worksheets/nope.xml"), "{message}");
    assert!(!message.contains("specified file"), "{message}");
}

#[test]
fn the_dimension_pre_flight_measures_a_sheet_behind_a_dot_dot_target() {
    let dir = tempfile::tempdir().unwrap();
    let far = format!("{ID_NAME_ROWS}<row r=\"400000\"><c r=\"XFD400000\"><v>7</v></c></row>");
    for (name, target) in [
        ("plain", "worksheets/sheet1.xml"),
        ("dotdot", "../xl/worksheets/sheet1.xml"),
    ] {
        let book = write_workbook_with_sheet_target(dir.path(), name, target, &far);
        let error = convert_to_csv_result(&book).unwrap_err();
        assert_eq!(error.kind(), "needs-memory", "{name}: {error}");
    }
}
