use crate::common::error_fields::{refuse, tag};
use crate::common::packages::zip_with;
use iqleb_core::OutputFormat;

#[test]
fn a_geojson_geometry_without_coordinates_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let body = br#"{"type":"Feature","geometry":{"type":"Nope"},"properties":{}}"#;
    let error = refuse(dir.path(), "a.geojson", body, OutputFormat::Csv);
    assert_eq!(tag(&error).as_deref(), Some("json-refused"), "{error}");
}

#[test]
fn a_workbook_part_cut_short_is_not_tagged_foreign_when_iqleb_words_it() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = zip_with(&[
        (
            "[Content_Types].xml",
            br#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/></Types>"#,
        ),
        (
            "xl/workbook.xml",
            br#"<?xml version="1.0"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheets><sheet name="a" sheetId="1" r:id="rId1"/>"#,
        ),
    ]);
    let error = refuse(dir.path(), "a.xlsx", &bytes, OutputFormat::Csv);
    assert!(error.to_string().contains("xl/workbook.xml"), "{error}");
    assert_eq!(tag(&error).as_deref(), Some("read-refused"), "{error}");
}
