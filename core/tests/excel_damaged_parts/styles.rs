use super::assert_refused_without_touching_the_destination;
use crate::excel_support::{hand_built_sheet, write_workbook_with_extras};
use iqleb_core::{convert, inspect, ConvertOptions, OutputFormat};

#[test]
fn a_malformed_style_reference_falls_back_to_other_not_a_panic() {
    let dir = tempfile::tempdir().unwrap();
    let styles = r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <cellXfs count="1"><xf numFmtId="999" fontId="0" fillId="0" borderId="0"/></cellXfs>
</styleSheet>"#;
    let sheet = hand_built_sheet(
        "",
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>n</t></is></c><c r="B1" t="inlineStr"><is><t>m</t></is></c></row>
           <row r="2"><c r="A2" s="0"><v>42</v></c><c r="B2" s="5"><v>7</v></c></row>"#,
    );
    let book = write_workbook_with_extras(dir.path(), "badstyle", &sheet, Some(styles), None, None);

    let info = inspect(&book, None).unwrap();
    assert_eq!(info.columns[0].ui_type.to_string(), "integer");
    assert_eq!(info.sample[0][0], Some("42".to_string()));
    assert_eq!(info.columns[1].ui_type.to_string(), "integer");
    assert_eq!(info.sample[0][1], Some("7".to_string()));
}

#[test]
fn valid_styles_format_dates_and_absent_styles_remain_a_valid_control() {
    let dir = tempfile::tempdir().unwrap();
    let sheet = hand_built_sheet(
        "",
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>d</t></is></c></row>
           <row r="2"><c r="A2" s="0"><v>45292</v></c></row>"#,
    );

    let valid_styles = r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <cellXfs count="1"><xf numFmtId="14" fontId="0" fillId="0" borderId="0"/></cellXfs>
</styleSheet>"#;
    let valid_book = write_workbook_with_extras(
        dir.path(),
        "valid_style",
        &sheet,
        Some(valid_styles),
        None,
        None,
    );
    let valid_info = inspect(&valid_book, None).unwrap();
    assert_eq!(valid_info.columns[0].ui_type.to_string(), "date");
    assert_eq!(valid_info.sample[0][0], Some("2024-01-01".to_string()));

    let valid_output = dir.path().join("valid.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    convert(&valid_book, &valid_output, &options, |_| {}).unwrap();
    assert_eq!(
        std::fs::read_to_string(&valid_output).unwrap(),
        "d\n2024-01-01\n"
    );

    let absent_book =
        write_workbook_with_extras(dir.path(), "absent_styles", &sheet, None, None, None);
    let absent_info = inspect(&absent_book, None).unwrap();
    assert_eq!(absent_info.columns[0].ui_type.to_string(), "integer");
    assert_eq!(absent_info.sample[0][0], Some("45292".to_string()));

    let absent_output = dir.path().join("absent.csv");
    convert(&absent_book, &absent_output, &options, |_| {}).unwrap();
    assert_eq!(
        std::fs::read_to_string(&absent_output).unwrap(),
        "d\n45292\n"
    );
}

#[test]
fn corrupt_styles_xml_is_rejected_instead_of_silently_converting_dates_to_serial_numbers() {
    let dir = tempfile::tempdir().unwrap();
    let sheet = hand_built_sheet(
        "",
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>d</t></is></c></row>
           <row r="2"><c r="A2" s="0"><v>45292</v></c></row>"#,
    );
    let corrupt_styles = r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <cellXfs count="1"><xf numFmtId="14""#;
    let book = write_workbook_with_extras(
        dir.path(),
        "corrupt_styles",
        &sheet,
        Some(corrupt_styles),
        None,
        None,
    );

    assert_refused_without_touching_the_destination(&book, "invalid-data");
}

#[test]
fn over_limit_styles_metadata_is_rejected_instead_of_silently_converting_dates_to_serial_numbers() {
    let dir = tempfile::tempdir().unwrap();
    let sheet = hand_built_sheet(
        "",
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>d</t></is></c></row>
           <row r="2"><c r="A2" s="0"><v>45292</v></c></row>"#,
    );
    let styles = format!(
        r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><cellXfs count="1"><xf numFmtId="14" fontId="0" fillId="0" borderId="0"/></cellXfs><!--{}--></styleSheet>"#,
        " ".repeat((16 * 1024 + 8) * 1024)
    );
    let book = write_workbook_with_extras(
        dir.path(),
        "over_limit_styles",
        &sheet,
        Some(&styles),
        None,
        None,
    );

    assert_refused_without_touching_the_destination(&book, "read-failed");
}
