use super::xlsx_damage_tags::sweep;
use crate::common::error_fields::field_text as field;
use iqleb_core::IqlebError;
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8"?><manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.2"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.spreadsheet"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>"#;
const KEPT_TEXT: [&str; 4] = [
    "Password required to decrypt",
    "compression method not supported",
    "CompressionMethodNotSupported",
    "XML element depth",
];
const KEPT_KINDS: [&str; 2] = ["decompression-bomb", "sheet-index-out-of-range"];

fn ods_bytes(method: CompressionMethod) -> Vec<u8> {
    let rows: String = (0..30)
        .map(|row| {
            format!(
                r#"<table:table-row><table:table-cell office:value-type="float" office:value="{id}"><text:p>{id}</text:p></table:table-cell><table:table-cell office:value-type="string"><text:p>name {row}</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="{value}"><text:p>{value}</text:p></table:table-cell></table:table-row>"#,
                id = row + 1000,
                value = f64::from(row) / 3.0 + 0.5
            )
        })
        .collect();
    let content = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.2"><office:body><office:spreadsheet><table:table table:name="Sheet">{rows}</table:table></office:spreadsheet></office:body></office:document-content>"#
    );
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(method);
    for (name, body) in [
        ("mimetype", "application/vnd.oasis.opendocument.spreadsheet"),
        ("META-INF/manifest.xml", MANIFEST),
        ("content.xml", content.as_str()),
    ] {
        writer.start_file(name, options).expect("start entry");
        writer.write_all(body.as_bytes()).expect("write entry");
    }
    writer.finish().expect("finish package").into_inner()
}

fn offence(error: &IqlebError) -> Option<String> {
    let text = error.to_string();
    if KEPT_KINDS.contains(&error.kind()) || KEPT_TEXT.iter().any(|kept| text.contains(kept)) {
        return None;
    }
    let tag = field(error, "detailTag");
    (error.kind() != "invalid-data" || tag == "foreign")
        .then(|| format!("{} {tag}: {text}", error.kind()))
}

#[test]
fn every_flip_and_truncation_of_a_deflated_ods_is_invalid_data_without_foreign() {
    sweep(
        "ods_damage_tags::every_flip_and_truncation_of_a_deflated_ods_is_invalid_data_without_foreign",
        "ods",
        &ods_bytes(CompressionMethod::Deflated),
        offence,
    );
}

#[test]
fn every_flip_and_truncation_of_a_stored_ods_is_invalid_data_without_foreign() {
    sweep(
        "ods_damage_tags::every_flip_and_truncation_of_a_stored_ods_is_invalid_data_without_foreign",
        "ods",
        &ods_bytes(CompressionMethod::Stored),
        offence,
    );
}
