use super::assert_refused_without_touching_the_destination;
use crate::excel_support::{hand_built_sheet, write_workbook_with_extras};
use iqleb_core::inspect;
use std::path::Path;

#[test]
fn over_limit_workbook_metadata_cannot_silently_reset_the_date_epoch() {
    let dir = tempfile::tempdir().unwrap();
    let sheet = hand_built_sheet(
        "",
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>d</t></is></c></row>
           <row r="2"><c r="A2" s="0"><v>1</v></c></row>"#,
    );
    let styles = r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <cellXfs count="1"><xf numFmtId="14" fontId="0" fillId="0" borderId="0"/></cellXfs>
</styleSheet>"#;
    let workbook = format!(
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sales" sheetId="1" r:id="rId1"/></sheets><!--{}--><workbookPr date1904="1"/></workbook>"#,
        " ".repeat((16 * 1024 + 8) * 1024)
    );
    let book = write_workbook_with_extras(
        dir.path(),
        "over_limit_workbook",
        &sheet,
        Some(styles),
        None,
        Some(&workbook),
    );

    assert_refused_without_touching_the_destination(&book, "read-failed");
}

#[test]
fn corrupt_workbook_metadata_is_rejected_and_absent_workbook_pr_remains_a_valid_control() {
    let dir = tempfile::tempdir().unwrap();
    let sheet = hand_built_sheet(
        "",
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>d</t></is></c></row>
           <row r="2"><c r="A2" s="0"><v>1</v></c></row>"#,
    );
    let styles = r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <cellXfs count="1"><xf numFmtId="14" fontId="0" fillId="0" borderId="0"/></cellXfs>
</styleSheet>"#;

    let control = write_workbook_with_extras(
        dir.path(),
        "absent_workbook_pr",
        &sheet,
        Some(styles),
        None,
        None,
    );
    let control_info = inspect(&control, None).unwrap();
    assert_eq!(control_info.columns[0].ui_type.to_string(), "date");
    assert_eq!(control_info.sample[0][0], Some("1900-01-01".to_string()));

    let corrupt = write_workbook_with_extras(
        dir.path(),
        "corrupt_workbook",
        &sheet,
        Some(styles),
        None,
        None,
    );
    corrupt_zip_entry(&corrupt, "xl/workbook.xml");

    assert_refused_without_touching_the_destination(&corrupt, "invalid-data");
}

fn corrupt_zip_entry(path: &Path, name: &str) {
    let (start, len) = {
        let file = std::fs::File::open(path).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();
        let entry = archive.by_name(name).unwrap();
        (
            entry.data_start().unwrap() as usize,
            entry.compressed_size() as usize,
        )
    };
    let mut bytes = std::fs::read(path).unwrap();
    for byte in bytes[start + len / 2..start + len].iter_mut() {
        *byte = 0xFF;
    }
    std::fs::write(path, &bytes).unwrap();
}
