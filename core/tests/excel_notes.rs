use super::excel_support::{
    hand_built_sheet, write_formatted_numbers, write_workbook_with_extras, DATE_AND_TIME_STYLES,
};
use iqleb_core::{convert, inspect, ConvertOptions, OutputFormat};
use rust_xlsxwriter::{Format, Workbook};
use std::path::{Path, PathBuf};

fn formula_workbook(
    dir: &Path,
    name: &str,
    calc_pr: &str,
    cells: [&str; 2],
    kind_of_total: &str,
) -> PathBuf {
    let workbook_xml = format!(
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sales" sheetId="1" r:id="rId1"/></sheets>{calc_pr}</workbook>"#
    );
    let sheet = hand_built_sheet(
        "",
        &format!(
            r#"<row r="1">
                 <c r="A1" t="inlineStr"><is><t>item</t></is></c>
                 <c r="B1" t="inlineStr"><is><t>qty</t></is></c>
                 <c r="C1" t="inlineStr"><is><t>{kind_of_total}</t></is></c>
               </row>
               <row r="2">
                 <c r="A2" t="inlineStr"><is><t>a</t></is></c>
                 <c r="B2"><v>2</v></c>
                 {}
               </row>
               <row r="3">
                 <c r="A3" t="inlineStr"><is><t>b</t></is></c>
                 <c r="B3"><v>3</v></c>
                 {}
               </row>"#,
            cells[0], cells[1]
        ),
    );
    write_workbook_with_extras(dir, name, &sheet, None, None, Some(&workbook_xml))
}

const FULL_CALC: &str = r#"<calcPr calcId="124519" fullCalcOnLoad="1"/>"#;

fn assert_uncalculated_note(book: &Path, columns: &[&str], count: u64) {
    let expected = iqleb_core::NoteDetail {
        columns: columns.iter().map(|c| c.to_string()).collect(),
        count: Some(count),
        ..iqleb_core::NoteDetail::new(iqleb_core::NoteKind::UncalculatedFormulas)
    };
    let info = inspect(book, None).unwrap();
    assert_eq!(
        info.note_details,
        std::slice::from_ref(&expected),
        "{:?}",
        info.notes
    );
    assert!(
        info.notes[0].contains(&format!("'{}'", columns[0])),
        "{:?}",
        info.notes
    );
    let output = book.with_extension("csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let report = convert(book, &output, &options, |_| {}).unwrap();
    assert_eq!(report.note_details, [expected], "{:?}", report.notes);
    assert_eq!(report.notes, info.notes);
}

fn assert_no_formula_note(book: &Path) {
    assert!(inspect(book, None).unwrap().note_details.is_empty());
    let output = book.with_extension("csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let report = convert(book, &output, &options, |_| {}).unwrap();
    assert!(report.note_details.is_empty(), "{:?}", report.notes);
}

#[test]
fn the_uncalculated_note_text_uses_single_spaces() {
    let dir = tempfile::tempdir().unwrap();
    let book = formula_workbook(
        dir.path(),
        "text",
        FULL_CALC,
        [
            r#"<c r="C2"><f>B2*2</f><v></v></c>"#,
            r#"<c r="C3"><f>B3*2</f><v></v></c>"#,
        ],
        "total",
    );
    assert_eq!(
        inspect(&book, None).unwrap().notes,
        ["column 'total': 2 formula cells were converted from stored results that may never have been calculated; open and save the workbook in a spreadsheet application to calculate them"]
    );
}

#[test]
fn a_single_uncalculated_formula_is_noted_in_the_singular() {
    let dir = tempfile::tempdir().unwrap();
    let book = formula_workbook(
        dir.path(),
        "single",
        FULL_CALC,
        [
            r#"<c r="C2"><f>B2*2</f><v></v></c>"#,
            r#"<c r="C3"><v>6</v></c>"#,
        ],
        "total",
    );
    assert_eq!(
        inspect(&book, None).unwrap().notes,
        ["column 'total': 1 formula cell was converted from stored results that may never have been calculated; open and save the workbook in a spreadsheet application to calculate them"]
    );
}

#[test]
fn a_sheet_starting_in_a_later_column_keeps_its_names_formats_and_notes() {
    let dir = tempfile::tempdir().unwrap();
    let sheet = hand_built_sheet(
        "",
        r#"<row r="1">
             <c r="D1" t="inlineStr"><is><t>total</t></is></c>
           </row>
           <row r="2">
             <c r="C2" s="1"><v>0.5</v></c>
             <c r="D2"><f>1+1</f><v></v></c>
           </row>"#,
    );
    let workbook_xml = format!(
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sales" sheetId="1" r:id="rId1"/></sheets>{FULL_CALC}</workbook>"#
    );
    let book = write_workbook_with_extras(
        dir.path(),
        "later",
        &sheet,
        Some(DATE_AND_TIME_STYLES),
        None,
        Some(&workbook_xml),
    );
    let output = book.with_extension("csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let report = convert(&book, &output, &options, |_| {}).unwrap();
    assert_eq!(
        std::fs::read_to_string(&output).unwrap(),
        "column_1,total\n12:00:00,\n"
    );
    assert_eq!(
        report.note_details,
        [iqleb_core::NoteDetail {
            columns: vec!["total".to_string()],
            count: Some(1),
            ..iqleb_core::NoteDetail::new(iqleb_core::NoteKind::UncalculatedFormulas)
        }]
    );
}

#[test]
fn openpyxl_style_empty_formula_results_are_noted() {
    let dir = tempfile::tempdir().unwrap();
    let book = formula_workbook(
        dir.path(),
        "openpyxl",
        FULL_CALC,
        [
            r#"<c r="C2"><f>B2*2</f><v></v></c>"#,
            r#"<c r="C3"><f>B3*2</f><v></v></c>"#,
        ],
        "total",
    );
    assert_uncalculated_note(&book, &["total"], 2);
}

#[test]
fn rust_xlsxwriter_style_zero_formula_results_are_noted() {
    let dir = tempfile::tempdir().unwrap();
    let book = formula_workbook(
        dir.path(),
        "rust_xlsxwriter",
        FULL_CALC,
        [
            r#"<c r="C2"><f>B2*2</f><v>0</v></c>"#,
            r#"<c r="C3"><f>B3*2</f><v>0</v></c>"#,
        ],
        "total",
    );
    assert_uncalculated_note(&book, &["total"], 2);
}

#[test]
fn an_empty_formula_result_without_full_calc_is_noted_for_its_column_only() {
    let dir = tempfile::tempdir().unwrap();
    let book = formula_workbook(
        dir.path(),
        "no-calc-pr",
        "",
        [
            r#"<c r="C2"><f>B2*2</f><v></v></c>"#,
            r#"<c r="C3"><f>B3*2</f><v>6</v></c>"#,
        ],
        "total",
    );
    assert_uncalculated_note(&book, &["total"], 1);
}

#[test]
fn calculated_formula_results_without_full_calc_are_not_noted() {
    let dir = tempfile::tempdir().unwrap();
    let book = formula_workbook(
        dir.path(),
        "excel",
        "",
        [
            r#"<c r="C2"><f>B2*2</f><v>4</v></c>"#,
            r#"<c r="C3"><f>B3*2</f><v>6</v></c>"#,
        ],
        "total",
    );
    assert_no_formula_note(&book);
}

#[test]
fn empty_string_formula_results_are_not_noted() {
    let dir = tempfile::tempdir().unwrap();
    let book = formula_workbook(
        dir.path(),
        "empty-str",
        "",
        [
            r#"<c r="C2" t="str"><f>""</f><v></v></c>"#,
            r#"<c r="C3" t="str"><f>"x"</f><v>x</v></c>"#,
        ],
        "label",
    );
    assert_no_formula_note(&book);
}

#[test]
fn full_calc_without_formulas_is_not_noted() {
    let dir = tempfile::tempdir().unwrap();
    let book = formula_workbook(
        dir.path(),
        "no-formulas",
        FULL_CALC,
        [r#"<c r="C2"><v>4</v></c>"#, r#"<c r="C3"><v>6</v></c>"#],
        "total",
    );
    assert_no_formula_note(&book);
}

#[test]
fn full_calc_with_stored_results_notes_the_formula_columns() {
    let dir = tempfile::tempdir().unwrap();
    let book = formula_workbook(
        dir.path(),
        "full-calc-cached",
        FULL_CALC,
        [
            r#"<c r="C2"><f>B2*2</f><v>4</v></c>"#,
            r#"<c r="C3"><f>B3*2</f><v>6</v></c>"#,
        ],
        "total",
    );
    assert_uncalculated_note(&book, &["total"], 2);
}

#[test]
fn a_rust_xlsxwriter_formula_column_is_noted_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let book = dir.path().join("written.xlsx");
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.write_string(0, 0, "qty").unwrap();
    sheet.write_string(0, 1, "total").unwrap();
    for row in 1..=2 {
        sheet.write_number(row, 0, f64::from(row)).unwrap();
        sheet
            .write_formula(row, 1, format!("=A{}*2", row + 1).as_str())
            .unwrap();
    }
    workbook.save(&book).unwrap();
    assert_uncalculated_note(&book, &["total"], 2);
}

#[test]
fn out_of_range_date_serials_add_a_type_normalized_note_naming_column_and_count() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_formatted_numbers(
        dir.path(),
        "bad.xlsx",
        "yyyy-mm-dd",
        &[45000.0, 2_958_466.0, 45001.0, -693_595.0],
    );
    let info = inspect(&path, None).unwrap();
    assert_eq!(info.columns[0].ui_type.to_string(), "string");
    assert_eq!(info.note_details.len(), 1, "{:?}", info.notes);
    assert_eq!(
        info.note_details[0].kind,
        iqleb_core::NoteKind::SerialDatesKept
    );
    assert_eq!(info.note_details[0].columns, ["d"]);
    assert_eq!(info.note_details[0].count, Some(2));
    assert_eq!(
        info.notes[0],
        "Changed column types: d -> text (2 date cells outside the Excel date range kept as serial numbers)"
    );
    let report = convert(
        &path,
        &dir.path().join("bad.csv"),
        &ConvertOptions {
            to: OutputFormat::Csv,
            ..Default::default()
        },
        |_| {},
    )
    .unwrap();
    assert_eq!(report.notes, info.notes);
    assert_eq!(report.note_details, info.note_details);
}

fn formulas_and_out_of_range_dates_book(dir: &Path) -> PathBuf {
    let sheet = hand_built_sheet(
        "",
        r#"<row r="1">
             <c r="A1" t="inlineStr"><is><t>d</t></is></c>
             <c r="B1" t="inlineStr"><is><t>total</t></is></c>
           </row>
           <row r="2">
             <c r="A2" s="0"><v>45000</v></c>
             <c r="B2"><f>1+1</f><v></v></c>
           </row>
           <row r="3">
             <c r="A3" s="0"><v>2958466</v></c>
             <c r="B3"><f>1+1</f><v></v></c>
           </row>"#,
    );
    write_workbook_with_extras(
        dir,
        "both",
        &sheet,
        Some(DATE_AND_TIME_STYLES),
        None,
        Some(&format!(
            r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sales" sheetId="1" r:id="rId1"/></sheets>{FULL_CALC}</workbook>"#
        )),
    )
}

#[test]
fn out_of_range_date_serial_note_coexists_with_the_uncalculated_formula_note() {
    let dir = tempfile::tempdir().unwrap();
    let book = formulas_and_out_of_range_dates_book(dir.path());
    let info = inspect(&book, None).unwrap();
    let text = info.notes.join("\n");
    assert!(text.contains("2 formula cells"), "{text}");
    assert!(
        text.contains("1 date cell outside the Excel date range"),
        "{text}"
    );
}

#[test]
fn both_the_formula_and_the_date_detail_reach_the_structured_details() {
    let dir = tempfile::tempdir().unwrap();
    let book = formulas_and_out_of_range_dates_book(dir.path());
    let expected = serde_json::json!([
        {"kind": "uncalculatedFormulas", "key": null, "columns": ["total"], "count": 2},
        {"kind": "serialDatesKept", "key": null, "columns": ["d"], "count": 1},
    ]);
    let info = inspect(&book, None).unwrap();
    assert_eq!(info.notes.len(), 1, "{:?}", info.notes);
    assert_eq!(serde_json::to_value(&info.note_details).unwrap(), expected);
    let report = convert(
        &book,
        &dir.path().join("both.csv"),
        &ConvertOptions {
            to: OutputFormat::Csv,
            ..Default::default()
        },
        |_| {},
    )
    .unwrap();
    assert_eq!(report.notes, info.notes);
    assert_eq!(report.note_details, info.note_details);
}

#[test]
fn several_date_details_follow_the_formula_detail_in_inspect_and_convert() {
    let dir = tempfile::tempdir().unwrap();
    let sheet = hand_built_sheet(
        "",
        r#"<row r="1">
             <c r="A1" t="inlineStr"><is><t>d1</t></is></c>
             <c r="B1" t="inlineStr"><is><t>d2</t></is></c>
             <c r="C1" t="inlineStr"><is><t>total</t></is></c>
           </row>
           <row r="2">
             <c r="A2" s="0"><v>45000</v></c>
             <c r="B2" s="0"><v>45000</v></c>
             <c r="C2"><f>1+1</f><v></v></c>
           </row>
           <row r="3">
             <c r="A3" s="0"><v>2958466</v></c>
             <c r="B3" s="0"><v>2958466</v></c>
             <c r="C3"><f>1+1</f><v></v></c>
           </row>
           <row r="4">
             <c r="A4" s="0"><v>2958467</v></c>
             <c r="B4" s="0"><v>45001</v></c>
             <c r="C4"><f>1+1</f><v></v></c>
           </row>"#,
    );
    let book = write_workbook_with_extras(
        dir.path(),
        "several",
        &sheet,
        Some(DATE_AND_TIME_STYLES),
        None,
        Some(&format!(
            r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sales" sheetId="1" r:id="rId1"/></sheets>{FULL_CALC}</workbook>"#
        )),
    );
    let expected = serde_json::json!([
        {"kind": "uncalculatedFormulas", "key": null, "columns": ["total"], "count": 3},
        {"kind": "serialDatesKept", "key": null, "columns": ["d1"], "count": 2},
        {"kind": "serialDatesKept", "key": null, "columns": ["d2"], "count": 1},
    ]);
    let info = inspect(&book, None).unwrap();
    assert_eq!(info.notes.len(), 1, "{:?}", info.notes);
    assert_eq!(serde_json::to_value(&info.note_details).unwrap(), expected);
    let report = convert(
        &book,
        &dir.path().join("several.csv"),
        &ConvertOptions {
            to: OutputFormat::Csv,
            ..Default::default()
        },
        |_| {},
    )
    .unwrap();
    assert_eq!(report.notes, info.notes);
    assert_eq!(
        serde_json::to_value(&report.note_details).unwrap(),
        expected
    );
}

#[test]
fn each_column_with_out_of_range_dates_gets_its_own_count() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("two.xlsx");
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    let format = Format::new().set_num_format("yyyy-mm-dd");
    sheet.write_string(0, 0, "a").unwrap();
    sheet.write_string(0, 1, "b").unwrap();
    for (row, (a, b)) in [
        (45000.0, 45000.0),
        (2_958_466.0, 2_958_466.0),
        (2_958_467.0, 45001.0),
    ]
    .into_iter()
    .enumerate()
    {
        sheet
            .write_number_with_format(row as u32 + 1, 0, a, &format)
            .unwrap();
        sheet
            .write_number_with_format(row as u32 + 1, 1, b, &format)
            .unwrap();
    }
    workbook.save(&path).unwrap();
    let info = inspect(&path, None).unwrap();
    assert_eq!(info.notes.len(), 1, "{:?}", info.notes);
    assert_eq!(
        serde_json::to_value(&info.note_details).unwrap(),
        serde_json::json!([
            {"kind": "serialDatesKept", "key": null, "columns": ["a"], "count": 2},
            {"kind": "serialDatesKept", "key": null, "columns": ["b"], "count": 1},
        ])
    );
}

#[test]
fn a_date_column_without_an_out_of_range_serial_has_no_note() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_formatted_numbers(dir.path(), "ok.xlsx", "yyyy-mm-dd", &[45000.0, 45001.0]);
    let info = inspect(&path, None).unwrap();
    assert_eq!(info.columns[0].ui_type.to_string(), "date");
    assert!(info.notes.is_empty(), "{:?}", info.notes);
}
