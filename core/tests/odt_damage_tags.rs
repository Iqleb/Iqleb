use crate::common::document_damage_sweep::sweep;
use iqleb_core::OutputFormat;
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0""#;
const MIMETYPE: &str = "application/vnd.oasis.opendocument.text";

fn odt_bytes(method: CompressionMethod) -> Vec<u8> {
    let paragraphs: String = (0..12)
        .map(|n| format!(r#"<text:p>Paragraph {n} of the sweep document</text:p>"#))
        .collect();
    let content = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content {NS} office:version="1.3"><office:body><office:text><text:h text:outline-level="1">Title</text:h>{paragraphs}<table:table table:name="T"><table:table-column/><table:table-row><table:table-cell><text:p>cell</text:p></table:table-cell></table:table-row></table:table></office:text></office:body></office:document-content>"#
    );
    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><office:document-styles {NS} office:version="1.3"><office:styles><style:style style:name="Standard" style:family="paragraph"/></office:styles></office:document-styles>"#
    );
    let meta = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><office:document-meta {NS} office:version="1.3"><office:meta><dc:title>Sweep</dc:title></office:meta></office:document-meta>"#
    );
    let manifest = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.3"><manifest:file-entry manifest:full-path="/" manifest:media-type="{MIMETYPE}"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/><manifest:file-entry manifest:full-path="styles.xml" manifest:media-type="text/xml"/><manifest:file-entry manifest:full-path="meta.xml" manifest:media-type="text/xml"/></manifest:manifest>"#
    );
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(method);
    for (name, body) in [
        ("mimetype", MIMETYPE.to_owned()),
        ("META-INF/manifest.xml", manifest),
        ("content.xml", content),
        ("styles.xml", styles),
        ("meta.xml", meta),
    ] {
        writer.start_file(name, options).expect("start entry");
        writer.write_all(body.as_bytes()).expect("write entry");
    }
    writer.finish().expect("finish package").into_inner()
}

#[test]
fn every_flip_and_truncation_of_a_deflated_odt_avoids_library_text() {
    sweep(
        "odt_damage_tags::every_flip_and_truncation_of_a_deflated_odt_avoids_library_text",
        "odt",
        OutputFormat::Markdown,
        &odt_bytes(CompressionMethod::Deflated),
    );
}

#[test]
fn every_flip_and_truncation_of_a_stored_odt_avoids_library_text() {
    sweep(
        "odt_damage_tags::every_flip_and_truncation_of_a_stored_odt_avoids_library_text",
        "odt",
        OutputFormat::Markdown,
        &odt_bytes(CompressionMethod::Stored),
    );
}
