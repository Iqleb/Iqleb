use super::super::excel_support::{
    hand_built_sheet, write_formatted_numbers, write_workbook_with_extras,
};
use super::support::*;
use crate::common;
use common::convert_to;
use iqleb_core::{inspect, OutputFormat};
use std::path::{Path, PathBuf};

#[test]
fn date1904_attribute_spellings_preserve_the_epoch() {
    let dir = tempfile::tempdir().unwrap();
    let styles = r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><cellXfs count="1"><xf numFmtId="14" fontId="0" fillId="0" borderId="0"/></cellXfs></styleSheet>"#;
    let sheet = hand_built_sheet(
        "",
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>d</t></is></c></row>
           <row r="2"><c r="A2" s="0"><v>1</v></c></row>"#,
    );
    for (index, (attribute, expected)) in [
        (r#" date1904="1""#, "1904-01-02"),
        (r#" date1904="true""#, "1904-01-02"),
        (r#" date1904="&#49;""#, "1904-01-02"),
        (r#" date1904="&#x31;""#, "1904-01-02"),
        (r#" date1904=" 1 ""#, "1904-01-02"),
        (r#" date1904=" true ""#, "1904-01-02"),
        (r#" date1904="0""#, "1900-01-01"),
        (r#" date1904="false""#, "1900-01-01"),
        (r#" date1904="&#48;""#, "1900-01-01"),
        (r#" date1904="&#x30;""#, "1900-01-01"),
        (r#" date1904=" 0 ""#, "1900-01-01"),
        ("", "1900-01-01"),
    ]
    .into_iter()
    .enumerate()
    {
        let workbook_xml = format!(
            r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><workbookPr{attribute}/><sheets><sheet name="Sales" sheetId="1" r:id="rId1"/></sheets></workbook>"#
        );
        let book = write_workbook_with_extras(
            dir.path(),
            &format!("spelling{index}"),
            &sheet,
            Some(styles),
            None,
            Some(&workbook_xml),
        );
        let info = inspect(&book, None).unwrap();
        assert_eq!(info.columns[0].ui_type.to_string(), "date", "{attribute}");
        assert_eq!(info.sample[0][0].as_deref(), Some(expected), "{attribute}");
        let csv = csv_of(&book);
        assert_eq!(csv.lines().nth(1), Some(expected), "csv {attribute}");
        let jsonl = std::fs::read_to_string(convert_to(&book, OutputFormat::Jsonl)).unwrap();
        assert!(jsonl.contains(expected), "jsonl {attribute}: {jsonl}");
    }
}

#[test]
fn out_of_range_date_serial_is_kept_as_text_not_a_crash() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_formatted_numbers(dir.path(), "far.xlsx", "yyyy-mm-dd", &[45000.0, -2e11]);

    let info = inspect(&path, None).unwrap();
    assert_eq!(info.columns[0].ui_type.to_string(), "string");
    assert_eq!(info.sample[0][0], Some("2023-03-15".to_string()));
    assert_eq!(info.sample[1][0], Some("-200000000000".to_string()));

    let csv = std::fs::read_to_string(convert_to(&path, OutputFormat::Csv)).unwrap();
    assert!(
        csv.contains("2023-03-15") && csv.contains("-200000000000"),
        "{csv}"
    );
}

#[test]
fn time_only_cells_read_the_same_in_the_1900_and_1904_date_systems() {
    let dir = tempfile::tempdir().unwrap();
    let w1900 = serial_shifts(dir.path(), "w1900", None);
    let w1904 = serial_shifts(dir.path(), "w1904", Some(DATE_1904_WORKBOOK));

    assert_eq!(csv_of(&w1904), csv_of(&w1900));
    assert_eq!(
        inspect(&w1904, None).unwrap().sample,
        inspect(&w1900, None).unwrap().sample
    );
}

const EPOCH_STYLES: &str = r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <numFmts count="4"><numFmt numFmtId="164" formatCode="yyyy-mm-dd"/><numFmt numFmtId="165" formatCode="d\-mmm\-yy"/><numFmt numFmtId="166" formatCode="yyyy-mm-dd hh:mm"/><numFmt numFmtId="167" formatCode="[h]:mm"/></numFmts>
  <cellXfs count="9"><xf numFmtId="14"/><xf numFmtId="15"/><xf numFmtId="17"/><xf numFmtId="164"/><xf numFmtId="165"/><xf numFmtId="19"/><xf numFmtId="166"/><xf numFmtId="167"/><xf numFmtId="0"/></cellXfs>
</styleSheet>"#;

fn serial_column(dir: &Path, name: &str, style: u32, serials: &[&str], date1904: bool) -> PathBuf {
    styled_column(dir, name, EPOCH_STYLES, style, serials, date1904)
}

#[test]
fn serial_zero_with_a_date_only_format_is_the_1904_epoch_day() {
    let dir = tempfile::tempdir().unwrap();
    for style in 0..=4 {
        let book = serial_column(dir.path(), "epoch", style, &["0", "1", "45000"], true);
        assert_eq!(
            csv_of(&book),
            "d\n1904-01-01\n1904-01-02\n2027-03-16\n",
            "style {style}"
        );
        assert_eq!(
            inspect(&book, None).unwrap().columns[0].ui_type.to_string(),
            "date"
        );
    }
}

#[test]
fn serial_zero_with_a_time_format_stays_a_time_of_day_in_1904() {
    let dir = tempfile::tempdir().unwrap();
    for (style, expected) in [
        (5, "00:00:00\n06:00:00"),
        (6, "00:00:00\n06:00:00"),
        (7, "00:00:00\n36:00:00"),
    ] {
        let serials = if style == 7 {
            ["0", "1.5"]
        } else {
            ["0", "0.25"]
        };
        let book = serial_column(dir.path(), "time", style, &serials, true);
        assert_eq!(csv_of(&book), format!("d\n{expected}\n"), "style {style}");
    }
}

#[test]
fn serial_zero_in_the_1900_system_and_in_a_general_cell_is_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    for style in 0..=4 {
        let book = serial_column(dir.path(), "epoch1900", style, &["0", "1", "45000"], false);
        assert_eq!(
            csv_of(&book),
            "d\n1899-12-31\n1900-01-01\n2023-03-15\n",
            "style {style}"
        );
    }
    let general = serial_column(dir.path(), "general", 8, &["0", "1"], true);
    assert_eq!(csv_of(&general), "d\n0\n1\n");
}

const DATE_SYSTEM_BOUNDS: [(bool, &str, &str); 2] =
    [(false, "-693593", "2958465"), (true, "-695055", "2957003")];

#[test]
fn serials_are_bounded_by_the_calendar_limits_of_the_workbooks_date_system() {
    let dir = tempfile::tempdir().unwrap();
    for (date1904, first, last) in DATE_SYSTEM_BOUNDS {
        let name = format!("inside{date1904}");
        let inside = serial_column(dir.path(), &name, 0, &[first, last], date1904);
        assert_eq!(csv_of(&inside), "d\n0001-01-01\n9999-12-31\n");
        assert!(inspect(&inside, None).unwrap().notes.is_empty());

        let before: f64 = first.parse::<f64>().unwrap() - 1.0;
        let after: f64 = last.parse::<f64>().unwrap() + 1.0;
        let (before, after) = (before.to_string(), after.to_string());
        let name = format!("outside{date1904}");
        let outside = serial_column(dir.path(), &name, 0, &[last, &before, &after], date1904);
        assert_eq!(
            csv_of(&outside),
            format!("d\n9999-12-31\n{before}\n{after}\n")
        );
        let info = inspect(&outside, None).unwrap();
        assert_eq!(info.columns[0].ui_type.to_string(), "string");
        assert_eq!(info.note_details[0].count, Some(2));
    }
}

#[test]
fn no_serial_near_the_upper_bound_is_written_as_a_year_above_9999() {
    let dir = tempfile::tempdir().unwrap();
    for (date1904, _, last) in DATE_SYSTEM_BOUNDS {
        let top: f64 = last.parse::<f64>().unwrap() + 1.0;
        let serials: Vec<String> = [
            f64::from_bits(top.to_bits() - 1),
            top - 0.0001,
            top,
            f64::from_bits(top.to_bits() + 1),
            top + 1462.0,
        ]
        .iter()
        .map(f64::to_string)
        .collect();
        let refs: Vec<&str> = serials.iter().map(String::as_str).collect();
        for style in [0, 6] {
            let name = format!("top{date1904}{style}");
            let book = serial_column(dir.path(), &name, style, &refs, date1904);
            let csv = csv_of(&book);
            assert!(!csv.contains('+'), "{date1904} {style}: {csv}");
            let info = inspect(&book, None).unwrap();
            let max = info.columns[0].stats.max.clone().unwrap_or_default();
            assert!(!max.contains("out of range"), "{date1904} {style}: {max}");
        }
    }
}
