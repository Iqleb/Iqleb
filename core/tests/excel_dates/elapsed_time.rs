use super::super::excel_support::{
    hand_built_sheet, write_formatted_numbers, write_workbook_with_extras,
};
use super::support::DATE_1904_WORKBOOK;
use crate::common;
use common::convert_to;
use iqleb_core::{inspect, OutputFormat};

#[test]
fn negative_elapsed_time_cells_carry_one_leading_sign() {
    let dir = tempfile::tempdir().unwrap();
    let styles = r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <numFmts count="1"><numFmt numFmtId="165" formatCode="[h]:mm"/></numFmts>
  <cellXfs count="1"><xf numFmtId="165" fontId="0" fillId="0" borderId="0"/></cellXfs>
</styleSheet>"#;
    let sheet = hand_built_sheet(
        "",
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>overtime</t></is></c></row>
           <row r="2"><c r="A2" s="0"><v>0.020833333333333332</v></c></row>
           <row r="3"><c r="A3" s="0"><v>-0.020833333333333332</v></c></row>
           <row r="4"><c r="A4" s="0"><v>-0.34375</v></c></row>"#,
    );
    let book = write_workbook_with_extras(
        dir.path(),
        "overtime_1904",
        &sheet,
        Some(styles),
        None,
        Some(DATE_1904_WORKBOOK),
    );

    let csv = std::fs::read_to_string(convert_to(&book, OutputFormat::Csv)).unwrap();
    assert_eq!(
        csv.lines().collect::<Vec<_>>(),
        vec!["overtime", "00:30:00", "-00:30:00", "-08:15:00"]
    );
}

#[test]
fn elapsed_time_preserves_quarter_seconds() {
    let dir = tempfile::tempdir().unwrap();
    let styles = r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><numFmts count="1"><numFmt numFmtId="165" formatCode="[h]:mm:ss.000"/></numFmts><cellXfs count="1"><xf numFmtId="165" fontId="0" fillId="0" borderId="0"/></cellXfs></styleSheet>"#;
    let rows = [0.25, 0.75, -0.25, 1.0, 90000.25]
        .into_iter()
        .enumerate()
        .map(|(i, seconds)| {
            format!(
                "<row r=\"{}\"><c r=\"A{}\" s=\"0\"><v>{}</v></c></row>",
                i + 2,
                i + 2,
                seconds / 86400.0,
            )
        })
        .collect::<String>();
    let sheet = hand_built_sheet(
        "",
        &format!(
            "<row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>elapsed</t></is></c></row>{rows}"
        ),
    );
    let input = write_workbook_with_extras(
        dir.path(),
        "elapsed",
        &sheet,
        Some(styles),
        None,
        Some(DATE_1904_WORKBOOK),
    );
    let output = convert_to(&input, OutputFormat::Jsonl);
    let actual: Vec<serde_json::Value> = std::fs::read_to_string(output)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    let expected: Vec<serde_json::Value> = [
        "00:00:00.250",
        "00:00:00.750",
        "-00:00:00.250",
        "00:00:01",
        "25:00:00.250",
    ]
    .into_iter()
    .map(|s| serde_json::json!({"elapsed": s}))
    .collect();
    assert_eq!(actual, expected);
}

#[test]
fn out_of_range_duration_serial_is_kept_as_text_not_a_crash() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_formatted_numbers(dir.path(), "dur.xlsx", "[h]:mm:ss", &[1.5, -1e15, 1e15]);

    let info = inspect(&path, None).unwrap();
    assert_eq!(info.sample[0][0], Some("36:00:00".to_string()));
    assert_eq!(info.sample[1][0], Some("-1000000000000000".to_string()));
    assert_eq!(info.sample[2][0], Some("1000000000000000".to_string()));

    let csv = std::fs::read_to_string(convert_to(&path, OutputFormat::Csv)).unwrap();
    assert!(csv.contains("-1000000000000000"), "{csv}");
}
