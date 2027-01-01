use super::super::dimensions::MAX_EXCEL_ROWS;
use super::*;

#[test]
fn a_panic_is_contained_as_a_generic_invalid_data_error_for_each_format() {
    for expected in ["XLS", "XLSB"] {
        let error = contained::<()>(Path::new("x.book"), expected, || {
            panic!("assertion failed: boom-17 at calamine/src/xls.rs")
        })
        .unwrap_err();
        assert!(matches!(error, IqlebError::InvalidData { .. }), "{error}");
        assert_eq!(
            error.to_string(),
            format!("'x.book' isn't valid \u{2014} expected {expected}: the Excel reader could not decode this file; it is probably damaged")
        );
        let fields = error.fields();
        assert!(
            fields.contains(&("detailTag", "excel-undecodable".to_string())),
            "{fields:?}"
        );
        assert!(
            fields.iter().all(|(_, value)| !value.contains("boom-17")),
            "{fields:?}"
        );
    }
}

#[test]
fn a_panic_is_silent_inside_the_contained_region() {
    contained::<()>(Path::new("x.book"), "XLS", || {
        assert!(crate::in_recovered_region());
        Ok(())
    })
    .unwrap();
    assert!(!crate::in_recovered_region());
}

#[test]
fn wide_trailing_rows_keep_the_excel_height() {
    let range = Range::from_sparse(
        (0..64)
            .map(|column| calamine::Cell::new((0, column), Data::String("x".into())))
            .collect(),
    )
    .unwrap();

    assert_eq!(
        trailing_rows(Some(MAX_EXCEL_ROWS), &range),
        usize::try_from(MAX_EXCEL_ROWS).unwrap() - range.height(),
    );
}

#[test]
fn a_workbook_of_chart_sheets_alone_refuses_its_default_sheet_as_a_chart() {
    let sheets = [Sheet {
        name: "Chart1".into(),
        kind: SheetKind::Chart,
        hidden: false,
    }];
    let error = resolve_sheet(Path::new("charts.xlsx"), &sheets, None).unwrap_err();
    assert_eq!(error.kind(), "empty-input");
    assert_eq!(
        error.to_string(),
        "'charts.xlsx' contains no data to convert — sheet 'Chart1' is a chart sheet, which holds no cells."
    );
}

fn listing(entries: &[(&str, bool, bool)]) -> Vec<Sheet> {
    entries
        .iter()
        .map(|&(name, chart, hidden)| Sheet {
            name: name.into(),
            kind: if chart {
                SheetKind::Chart
            } else {
                SheetKind::Worksheet
            },
            hidden,
        })
        .collect()
}

fn default_sheet(entries: &[(&str, bool, bool)]) -> String {
    let sheets = listing(entries);
    resolve_sheet(Path::new("book.xlsx"), &sheets, None).unwrap()
}

#[test]
fn the_default_sheet_skips_a_leading_hidden_or_very_hidden_sheet() {
    assert_eq!(
        default_sheet(&[("lookup", false, true), ("Orders", false, false)]),
        "Orders"
    );
    assert_eq!(
        default_sheet(&[
            ("lookup", false, true),
            ("config", false, true),
            ("Orders", false, false)
        ]),
        "Orders"
    );
}

#[test]
fn the_default_sheet_falls_back_to_a_hidden_worksheet_when_none_is_visible() {
    assert_eq!(
        default_sheet(&[("lookup", false, true), ("config", false, true)]),
        "lookup"
    );
    assert_eq!(
        default_sheet(&[("Chart1", true, false), ("lookup", false, true)]),
        "lookup"
    );
}

#[test]
fn the_default_sheet_skips_hidden_and_chart_sheets_together() {
    assert_eq!(
        default_sheet(&[
            ("Chart1", true, false),
            ("lookup", false, true),
            ("Orders", false, false)
        ]),
        "Orders"
    );
    assert_eq!(
        default_sheet(&[
            ("lookup", false, true),
            ("Chart1", true, false),
            ("Orders", false, false)
        ]),
        "Orders"
    );
}

#[test]
fn explicit_selectors_still_reach_a_hidden_sheet_and_indices_count_hidden_sheets() {
    let sheets = listing(&[("lookup", false, true), ("Orders", false, false)]);
    let book = Path::new("book.xlsx");
    assert_eq!(
        resolve_sheet(book, &sheets, Some(&SheetSelector::Index(0))).unwrap(),
        "lookup"
    );
    assert_eq!(
        resolve_sheet(book, &sheets, Some(&SheetSelector::Index(1))).unwrap(),
        "Orders"
    );
    assert_eq!(
        resolve_sheet(book, &sheets, Some(&SheetSelector::Name("lookup".into()))).unwrap(),
        "lookup"
    );
    assert_eq!(
        resolve_sheet(book, &sheets, Some(&SheetSelector::All)).unwrap(),
        "Orders"
    );
}

#[test]
fn an_all_digit_value_selects_the_sheet_with_that_name_before_the_index() {
    let sheets = listing(&[
        ("2024", false, false),
        ("1", false, false),
        ("Sheet1", false, false),
    ]);
    let book = Path::new("book.xlsx");
    let by_index = |i: usize| resolve_sheet(book, &sheets, Some(&SheetSelector::Index(i)));
    assert_eq!(by_index(2024).unwrap(), "2024");
    assert_eq!(by_index(1).unwrap(), "1");
    assert_eq!(by_index(0).unwrap(), "2024");
    assert_eq!(by_index(2).unwrap(), "Sheet1");
    assert_eq!(by_index(3).unwrap_err().kind(), "sheet-index-out-of-range");
}

fn write_state_workbook(dir: &Path, states: [&str; 2]) -> std::path::PathBuf {
    use std::io::Write;
    let path = dir.join("states.xlsx");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let state = |state: &str| {
        if state.is_empty() {
            String::new()
        } else {
            format!(r#" state="{state}""#)
        }
    };
    let workbook = format!(
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="lookup" sheetId="1"{} r:id="rId1"/><sheet name="Orders" sheetId="2"{} r:id="rId2"/></sheets></workbook>"#,
        state(states[0]),
        state(states[1]),
    );
    let sheet = |header: &str, value: &str| {
        format!(
            r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>{header}</t></is></c></row><row r="2"><c r="A2" t="inlineStr"><is><t>{value}</t></is></c></row></sheetData></worksheet>"#
        )
    };
    let parts = [
        (
            "_rels/.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#.to_string(),
        ),
        ("xl/workbook.xml", workbook),
        (
            "xl/_rels/workbook.xml.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet2.xml"/></Relationships>"#.to_string(),
        ),
        ("xl/worksheets/sheet1.xml", sheet("code", "A")),
        ("xl/worksheets/sheet2.xml", sheet("order", "1")),
    ];
    for (entry, body) in parts {
        zip.start_file(entry, opts).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    path
}

fn first_cell_of_default_sheet(path: &Path, streaming: bool) -> String {
    let source = if streaming {
        open_streaming(path, None, &ConversionCancellation::new())
    } else {
        open(path, None, &ConversionCancellation::new())
    };
    source.unwrap().schema.field(0).name().clone()
}

#[test]
fn the_calamine_and_streaming_xlsx_readers_agree_on_the_default_and_the_listing() {
    let dir = tempfile::tempdir().unwrap();
    for (states, hidden) in [
        (["hidden", ""], [true, false]),
        (["veryHidden", "visible"], [true, false]),
        (["", ""], [false, false]),
    ] {
        let path = write_state_workbook(dir.path(), states);
        let calamine = sheets(&path).unwrap();
        let streaming = sheets_streaming(&path).unwrap();
        assert_eq!(calamine, streaming, "{states:?}");
        assert_eq!(
            calamine
                .iter()
                .map(|sheet| sheet.hidden)
                .collect::<Vec<_>>(),
            hidden,
            "{states:?}"
        );
        let expected = if hidden[0] { "order" } else { "code" };
        for streaming in [false, true] {
            assert_eq!(
                first_cell_of_default_sheet(&path, streaming),
                expected,
                "{states:?} streaming={streaming}"
            );
        }
    }
}
