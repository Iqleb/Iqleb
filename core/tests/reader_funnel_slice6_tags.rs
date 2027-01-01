use crate::common::error_fields::{assert_tag, refuse, tag};
use iqleb_core::OutputFormat;
use std::io::Write;

#[test]
fn a_geojson_in_another_coordinate_system_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let body = br#"{"type":"FeatureCollection","crs":{"type":"name","properties":{"name":"EPSG:3857"}},"features":[]}"#;
    let error = refuse(dir.path(), "a.geojson", body, OutputFormat::Csv);
    assert_tag(&error, "json-refused", "never reprojects");
}

#[test]
fn a_kml_with_entities_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let body = b"<?xml version=\"1.0\"?><!DOCTYPE kml [<!ENTITY x \"y\">]><kml/>";
    let error = refuse(dir.path(), "a.kml", body, OutputFormat::Csv);
    assert_tag(&error, "read-refused", "entit");
}

#[test]
fn a_json_record_with_a_repeated_key_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let error = refuse(
        dir.path(),
        "a.json",
        br#"[{"a":1,"a":2}]"#,
        OutputFormat::Csv,
    );
    assert_tag(&error, "json-refused", "duplicate key");
}

#[test]
fn a_vcard_with_a_broken_utf16_body_is_not_tagged_foreign() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(
        "BEGIN:VCARD\r\nFN:A\r\nEND:VCARD\r\n"
            .encode_utf16()
            .flat_map(u16::to_le_bytes),
    );
    bytes.push(0x41);
    let error = refuse(dir.path(), "a.vcf", &bytes, OutputFormat::Csv);
    assert_ne!(tag(&error).as_deref(), Some("foreign"), "{error}");
}

fn ods_zip(content: &str) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("mimetype", stored).unwrap();
    zip.write_all(b"application/vnd.oasis.opendocument.spreadsheet")
        .unwrap();
    zip.start_file("content.xml", stored).unwrap();
    zip.write_all(content.as_bytes()).unwrap();
    zip.finish().unwrap().into_inner()
}

#[test]
fn an_ods_with_nested_tables_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let content = r#"<?xml version="1.0"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"><office:body><office:spreadsheet><table:table table:name="a"><table:table table:name="b"/></table:table></office:spreadsheet></office:body></office:document-content>"#;
    let error = refuse(dir.path(), "a.ods", &ods_zip(content), OutputFormat::Csv);
    assert_tag(&error, "ods-refused", "nested table");
}

#[test]
fn an_ods_content_xml_cut_inside_a_tag_keeps_the_library_message_foreign() {
    let dir = tempfile::tempdir().unwrap();
    let error = refuse(
        dir.path(),
        "a.ods",
        &ods_zip("<office:document-content"),
        OutputFormat::Csv,
    );
    assert_tag(&error, "foreign", "content.xml: syntax error");
}
