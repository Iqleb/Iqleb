use crate::common;

use super::excel_support::{
    directory_entries, hand_built_sheet, jsonl_of, write_hand_built_workbook,
};
use common::{convert_to, write_file};
use iqleb_core::{convert, inspect, ConvertOptions, IqlebError, OutputFormat};
use std::path::Path;

#[test]
fn truncated_sheet_xml_is_rejected_instead_of_silently_completed() {
    let dir = tempfile::tempdir().unwrap();
    let book = write_hand_built_workbook(
        dir.path(),
        "truncated-sheet",
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>id</t></is></c></row><row r="2"><c r="A2"><v>7"#,
    );

    let inspect_err = inspect(&book, None).unwrap_err();
    assert_eq!(inspect_err.kind(), "invalid-data");
    assert!(
        inspect_err.to_string().contains("truncated-sheet.xlsx"),
        "the diagnostic should retain the input path: {inspect_err}"
    );

    let output = dir.path().join("truncated.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let convert_err = convert(&book, &output, &options, |_| {}).unwrap_err();
    assert_eq!(convert_err.kind(), "invalid-data");
    assert!(
        !output.exists(),
        "a truncated sheet must not leave partial output"
    );
}

fn jsonl_rows_of(book: &Path, dir: &Path) -> (Option<u64>, Vec<String>) {
    let info = inspect(book, None).unwrap();
    let output = dir.join("rows.jsonl");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    let report = convert(book, &output, &options, |_| {}).unwrap();
    assert_eq!(Some(report.rows), info.row_count);
    let lines = std::fs::read_to_string(&output)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect();
    (info.row_count, lines)
}

#[test]
fn trailing_style_only_and_height_only_rows_are_not_records() {
    let dir = tempfile::tempdir().unwrap();
    let xml = hand_built_sheet(
        r#"<dimension ref="A1:B2005"/>"#,
        &format!(
            r#"<row r="1"><c r="A1" t="inlineStr"><is><t>id</t></is></c><c r="B1" t="inlineStr"><is><t>name</t></is></c></row>
               <row r="2"><c r="A2"><v>7</v></c><c r="B2" s="1"/></row>
               <row r="3"><c r="A3" s="1"/><c r="B3" s="1"/></row>
               <row r="4"><c r="A4"><v>8</v></c><c r="B4" t="inlineStr"><is><t>x</t></is></c></row>
               {}
               <row r="2005" ht="30" customHeight="1"/>"#,
            (5..=2004)
                .map(|r| format!(
                    r#"<row r="{r}"><c r="A{r}" s="1"/><c r="B{r}" s="1" t="n"></c></row>"#
                ))
                .collect::<String>()
        ),
    );
    let book = write_hand_built_workbook(dir.path(), "styled", &xml);

    let (rows, lines) = jsonl_rows_of(&book, dir.path());
    assert_eq!(rows, Some(3));
    assert_eq!(
        lines,
        vec![
            r#"{"id":7,"name":null}"#,
            r#"{"id":null,"name":null}"#,
            r#"{"id":8,"name":"x"}"#
        ]
    );
}

#[test]
fn trailing_null_rows_written_by_iqleb_survive_a_read_back_without_notes() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "nulls.csv", "id,name\n1,a\n,\n2,\n,\n,\n");
    let book = convert_to(&csv, OutputFormat::Xlsx);

    let output = dir.path().join("back.jsonl");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    let report = convert(&book, &output, &options, |_| {}).unwrap();
    assert_eq!(report.rows, 5);
    assert!(report.notes.is_empty(), "{:?}", report.notes);
}

#[test]
fn an_all_null_row_is_written_as_an_empty_string_formula_in_column_a_only() {
    use std::io::Read;

    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "nulls.csv", "id,name\n1,a\n,\n2,b\n,\n");
    let book = convert_to(&csv, OutputFormat::Xlsx);

    let mut archive = zip::ZipArchive::new(std::fs::File::open(&book).unwrap()).unwrap();
    let mut sheet = String::new();
    archive
        .by_name("xl/worksheets/sheet1.xml")
        .unwrap()
        .read_to_string(&mut sheet)
        .unwrap();
    for row in [3, 5] {
        let cell =
            format!(r#"<row r="{row}"><c r="A{row}" s="2" t="str"><f>""</f><v></v></c></row>"#);
        assert!(sheet.contains(&cell), "{sheet}");
    }
    assert_eq!(sheet.matches("<f>").count(), 2, "{sheet}");
    assert_eq!(inspect(&book, None).unwrap().row_count, Some(4));
}

#[test]
fn blank_rows_between_values_of_a_hand_built_workbook_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let xml = hand_built_sheet(
        r#"<dimension ref="A1:A5"/>"#,
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>id</t></is></c></row>
           <row r="2"><c r="A2"><v>7</v></c></row>
           <row r="3"/>
           <row r="4"><c r="A4"/></row>
           <row r="5"><c r="A5"><v>8</v></c></row>
           <row r="6"><c r="A6"/></row>"#,
    );
    let book = write_hand_built_workbook(dir.path(), "blanks", &xml);

    let (rows, lines) = jsonl_rows_of(&book, dir.path());
    assert_eq!(rows, Some(4));
    assert_eq!(
        lines,
        vec![
            r#"{"id":7}"#,
            r#"{"id":null}"#,
            r#"{"id":null}"#,
            r#"{"id":8}"#
        ]
    );
}

#[test]
fn a_row_number_past_excels_limit_is_not_believed() {
    let dir = tempfile::tempdir().unwrap();
    let xml = hand_built_sheet(
        "",
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>id</t></is></c></row>
           <row r="2"><c r="A2"><v>1</v></c></row>
           <row r="2000000"/>"#,
    );
    let book = write_hand_built_workbook(dir.path(), "absurd_row", &xml);

    let info = inspect(&book, None).unwrap();
    assert_eq!(info.row_count, Some(1));
}

#[test]
fn a_leading_blank_row_is_trimmed_and_a_mid_sheet_gap_is_padded() {
    let dir = tempfile::tempdir().unwrap();
    let xml = hand_built_sheet(
        "",
        r#"<row r="1"/>
           <row r="2"><c r="A2" t="inlineStr"><is><t>id</t></is></c></row>
           <row r="3"><c r="A3"><v>1</v></c></row>
           <row r="6"><c r="A6"><v>6</v></c></row>"#,
    );
    let book = write_hand_built_workbook(dir.path(), "gaps", &xml);

    let (rows, lines) = jsonl_rows_of(&book, dir.path());
    assert_eq!(rows, Some(4));
    assert_eq!(
        lines,
        vec![
            r#"{"id":1}"#,
            r#"{"id":null}"#,
            r#"{"id":null}"#,
            r#"{"id":6}"#,
        ]
    );
}

#[test]
fn xlsx_coordinates_populated_out_of_grid_row_is_refused() {
    assert_invalid_coordinates_preserve_outputs(
        r#"<row r="1048577"><c r="A1048577"><v>7</v></c></row>"#,
    );
}

#[test]
fn xlsx_coordinates_populated_out_of_grid_cell_is_refused() {
    assert_invalid_coordinates_preserve_outputs(
        r#"<row r="2"><c r="A2"><v>7</v></c><c r="XFE2"><v>99</v></c></row>"#,
    );
}

#[test]
fn xlsx_coordinates_malformed_rows_are_refused() {
    for row in ["0", "-1", "", "two", "2junk", "4294967296", "1"] {
        assert_invalid_coordinates_preserve_outputs(&format!(
            r#"<row r="{row}"><c><v>7</v></c></row>"#,
        ));
    }
    for rows in [
        r#"<row r="2"><c><v>7</v></c></row><row r="2"><c><v>99</v></c></row>"#,
        r#"<row r="3"><c><v>7</v></c></row><row r="2"><c><v>99</v></c></row>"#,
        r#"<row r="2" r="3"><c><v>7</v></c></row>"#,
        r#"<row r="&bogus;"><c><v>7</v></c></row>"#,
    ] {
        assert_invalid_coordinates_preserve_outputs(rows);
    }
}

#[test]
fn xlsx_coordinates_malformed_cells_are_refused() {
    for reference in [
        "",
        "A",
        "2",
        "A0",
        "A-1",
        "A+2",
        "A2junk",
        "$A$2",
        "A1",
        "A3",
        "A1048577",
        "A4294967296",
        "XFE2",
        "ZZZZZZZZZZZZZZZZZZ2",
        " A2",
        "A2 ",
        "é2",
        "&bogus;",
    ] {
        for value in ["<v>99</v>", ""] {
            assert_invalid_coordinates_preserve_outputs(&format!(
                r#"<row r="2"><c r="{reference}">{value}</c></row>"#,
            ));
        }
        assert_invalid_coordinates_preserve_outputs(&format!(
            r#"<row r="2"><c r="{reference}"/></row>"#,
        ));
    }
    for cells in [
        r#"<c r="A2"><v>7</v></c><c r="A2"><v>99</v></c>"#,
        r#"<c r="A2"><v>7</v></c><c r="A2"/>"#,
        r#"<c r="A2"/><c r="A2"><v>99</v></c>"#,
        r#"<c r="A2" r="B2"><v>7</v></c>"#,
        r#"<c r="XFD2"><v>7</v></c><c><v>99</v></c>"#,
        r#"<c r="B2"><v>7</v></c><c r="A2"><v>99</v></c><c><v>5</v></c>"#,
    ] {
        assert_invalid_coordinates_preserve_outputs(&format!(r#"<row r="2">{cells}</row>"#));
    }
}

#[test]
fn xlsx_coordinates_late_invalid_cell_is_refused() {
    let mut rows = String::new();
    for row in 2..9000 {
        rows.push_str(&format!(r#"<row r="{row}"><c><v>7</v></c></row>"#));
    }
    rows.push_str(r#"<row r="9000"><c r="XFE9000"><v>99</v></c></row>"#);
    assert_invalid_coordinates_preserve_outputs(&rows);
}

#[test]
fn xlsx_coordinates_unsigned_row_lexical_forms_preserve_values() {
    for row in ["+2", "0002"] {
        let dir = tempfile::tempdir().unwrap();
        let xml = hand_built_sheet(
            "",
            &format!(
                r#"<row r="1"><c t="inlineStr"><is><t>id</t></is></c></row>
                   <row r="{row}"><c r="A2"><v>7</v></c></row>"#,
            ),
        );
        let book = write_hand_built_workbook(dir.path(), "unsigned_row", &xml);
        assert_eq!(
            inspect(&book, None).unwrap().sample,
            vec![vec![Some("7".into())]]
        );
        let output = convert_to(&book, OutputFormat::Jsonl);
        assert_eq!(std::fs::read_to_string(output).unwrap(), "{\"id\":7}\n");
    }
}

#[test]
fn xlsx_coordinates_omitted_references_and_reordered_columns_preserve_values() {
    let dir = tempfile::tempdir().unwrap();
    let xml = hand_built_sheet(
        "",
        r#"<row/><row></row>
           <row><c r="A3" t="inlineStr"><is><t>id</t></is></c><c t="inlineStr"><is><t>amount</t></is></c></row>
           <row><c r="B4"><v>99</v></c><c r="A4"><v>7</v></c></row>
           <row r="1048577"/><row r="1048577"></row>
           <row><c><v>8</v></c><c><v>100</v></c></row>
           <row r="7"><c r="B7"><v>101</v></c></row>"#,
    );
    let book = write_hand_built_workbook(dir.path(), "valid_coordinates", &xml);
    let info = inspect(&book, None).unwrap();
    assert_eq!(info.row_count, Some(4));
    let output = convert_to(&book, OutputFormat::Jsonl);
    let rows: Vec<serde_json::Value> = std::fs::read_to_string(output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(
        rows,
        vec![
            serde_json::json!({"id": 7, "amount": 99}),
            serde_json::json!({"id": 8, "amount": 100}),
            serde_json::json!({"id": null, "amount": null}),
            serde_json::json!({"id": null, "amount": 101}),
        ]
    );
}

fn assert_invalid_coordinates_preserve_outputs(rows: &str) {
    let dir = tempfile::tempdir().unwrap();
    let xml = hand_built_sheet(
        "",
        &format!(
            r#"<row r="1"><c r="A1" t="inlineStr"><is><t>id</t></is></c><c r="B1" t="inlineStr"><is><t>amount</t></is></c></row>{rows}"#,
        ),
    );
    let book = write_hand_built_workbook(dir.path(), "invalid_coordinates", &xml);
    let source = std::fs::read(&book).unwrap();
    let assert_error = |error: IqlebError| {
        assert_eq!(error.kind(), "invalid-data");
        assert!(error.to_string().contains("coordinate"), "{error}");
        match error {
            IqlebError::InvalidData { path, .. } => assert_eq!(path, book.display().to_string()),
            other => panic!("unexpected error: {other}"),
        }
    };
    for to in [
        OutputFormat::Jsonl,
        OutputFormat::Csv,
        OutputFormat::Parquet,
    ] {
        let output = dir.path().join(format!("out.{}", to.extension()));
        let options = ConvertOptions {
            to,
            ..Default::default()
        };
        for existing in [true, false] {
            let prior = b"old complete output\x00\xff";
            if existing {
                std::fs::write(&output, prior).unwrap();
            }
            let before = directory_entries(dir.path());
            assert_error(convert(&book, &output, &options, |_| {}).expect_err(rows));
            assert_eq!(directory_entries(dir.path()), before);
            assert_eq!(std::fs::read(&book).unwrap(), source);
            if existing {
                assert_eq!(std::fs::read(&output).unwrap(), prior);
                std::fs::remove_file(&output).unwrap();
            } else {
                assert!(!output.exists());
            }
        }
    }
    assert_error(inspect(&book, None).expect_err(rows));
    assert_eq!(std::fs::read(&book).unwrap(), source);
}

#[test]
fn empty_leading_columns_do_not_become_null_columns() {
    let dir = tempfile::tempdir().unwrap();
    let xml = hand_built_sheet(
        "",
        r#"<row r="3"><c r="C3" t="inlineStr"><is><t>id</t></is></c><c r="D3" t="inlineStr"><is><t>name</t></is></c></row>
           <row r="4"><c r="C4"><v>1</v></c><c r="D4" t="inlineStr"><is><t>a</t></is></c></row>"#,
    );
    let book = write_hand_built_workbook(dir.path(), "offset", &xml);
    assert_eq!(jsonl_of(&book, dir.path()), vec![r#"{"id":1,"name":"a"}"#]);
}

#[test]
fn formatted_but_empty_trailing_columns_are_dropped_and_inner_gaps_kept() {
    let dir = tempfile::tempdir().unwrap();
    let xml = hand_built_sheet(
        "",
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>id</t></is></c><c r="B1" s="0"/><c r="C1" t="inlineStr"><is><t>amount</t></is></c><c r="D1" s="0" t="n"></c><c r="H1" s="0"/></row>
           <row r="2"><c r="A2"><v>1</v></c><c r="C2"><v>10.5</v></c><c r="D2" s="0"/><c r="H2" s="0"/></row>"#,
    );
    let book = write_hand_built_workbook(dir.path(), "bordered", &xml);
    let info = inspect(&book, None).unwrap();
    let names: Vec<_> = info.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["id", "column_2", "amount"]);
    assert_eq!(
        jsonl_of(&book, dir.path()),
        vec![r#"{"id":1,"column_2":null,"amount":10.5}"#]
    );
}
