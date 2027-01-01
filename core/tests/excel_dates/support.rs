use super::super::excel_support::{
    hand_built_sheet, write_workbook_with_extras, DATE_AND_TIME_STYLES,
};
use crate::common;
use common::convert_to;
use iqleb_core::OutputFormat;
use std::path::{Path, PathBuf};

pub(super) const DATE_1904_WORKBOOK: &str = r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><workbookPr date1904="1"/><sheets><sheet name="Sales" sheetId="1" r:id="rId1"/></sheets></workbook>"#;

pub(super) fn csv_of(book: &Path) -> String {
    std::fs::read_to_string(convert_to(book, OutputFormat::Csv)).unwrap()
}

pub(super) fn serial_shifts(dir: &Path, name: &str, workbook_xml: Option<&str>) -> PathBuf {
    let sheet = hand_built_sheet(
        "",
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>shift</t></is></c><c r="B1" t="inlineStr"><is><t>start</t></is></c></row>
           <row r="2"><c r="A2" t="inlineStr"><is><t>early</t></is></c><c r="B2" s="1"><v>0.25</v></c></row>
           <row r="3"><c r="A3" t="inlineStr"><is><t>late</t></is></c><c r="B3" s="1"><v>0.9375</v></c></row>"#,
    );
    write_workbook_with_extras(
        dir,
        name,
        &sheet,
        Some(DATE_AND_TIME_STYLES),
        None,
        workbook_xml,
    )
}

pub(super) fn day_and_start(dir: &Path, name: &str, day: &str, start: &str, iso: bool) -> PathBuf {
    let (day_cell, start_cell) = if iso {
        (
            format!(r#"<c r="A2" s="0" t="d"><v>{day}</v></c>"#),
            format!(r#"<c r="B2" s="1" t="d"><v>{start}</v></c>"#),
        )
    } else {
        (
            format!(r#"<c r="A2" s="0"><v>{day}</v></c>"#),
            format!(r#"<c r="B2" s="1"><v>{start}</v></c>"#),
        )
    };
    let sheet = hand_built_sheet(
        "",
        &format!(
            r#"<row r="1"><c r="A1" t="inlineStr"><is><t>day</t></is></c><c r="B1" t="inlineStr"><is><t>start</t></is></c></row><row r="2">{day_cell}{start_cell}</row>"#
        ),
    );
    write_workbook_with_extras(dir, name, &sheet, Some(DATE_AND_TIME_STYLES), None, None)
}

pub(super) fn styled_column(
    dir: &Path,
    name: &str,
    styles: &str,
    style: u32,
    serials: &[&str],
    date1904: bool,
) -> PathBuf {
    let rows: String = serials
        .iter()
        .enumerate()
        .map(|(i, v)| {
            format!(
                r#"<row r="{0}"><c r="A{0}" s="{style}"><v>{v}</v></c></row>"#,
                i + 2
            )
        })
        .collect();
    let sheet = hand_built_sheet(
        "",
        &format!(r#"<row r="1"><c r="A1" t="inlineStr"><is><t>d</t></is></c></row>{rows}"#),
    );
    let workbook = date1904.then_some(DATE_1904_WORKBOOK);
    write_workbook_with_extras(dir, name, &sheet, Some(styles), None, workbook)
}
