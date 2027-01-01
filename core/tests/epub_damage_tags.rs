use crate::common::document_damage_sweep::sweep;
use iqleb_core::OutputFormat;
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const CONTAINER: &str = r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;
const PACKAGE: &str = r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Sweep Book</dc:title><dc:creator>A. Writer</dc:creator><dc:language>en</dc:language></metadata><manifest><item id="c1" href="ch1.xhtml" media-type="application/xhtml+xml"/><item id="c2" href="ch2.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c1"/><itemref idref="c2"/></spine></package>"#;

fn chapter(body: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>t</title></head><body>{body}</body></html>"#
    )
}

fn epub_bytes(method: CompressionMethod) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    writer
        .start_file("mimetype", stored)
        .expect("start mimetype");
    writer
        .write_all(b"application/epub+zip")
        .expect("write mimetype");
    let options = SimpleFileOptions::default().compression_method(method);
    for (name, body) in [
        ("META-INF/container.xml", CONTAINER.to_owned()),
        ("OEBPS/content.opf", PACKAGE.to_owned()),
        (
            "OEBPS/ch1.xhtml",
            chapter("<h1>One</h1><p>First chapter text.</p>"),
        ),
        (
            "OEBPS/ch2.xhtml",
            chapter("<h1>Two</h1><p>Second chapter text.</p><ul><li>item</li></ul>"),
        ),
    ] {
        writer.start_file(name, options).expect("start entry");
        writer.write_all(body.as_bytes()).expect("write entry");
    }
    writer.finish().expect("finish package").into_inner()
}

#[test]
fn every_flip_and_truncation_of_a_deflated_epub_avoids_library_text() {
    sweep(
        "epub_damage_tags::every_flip_and_truncation_of_a_deflated_epub_avoids_library_text",
        "epub",
        OutputFormat::Markdown,
        &epub_bytes(CompressionMethod::Deflated),
    );
}

#[test]
fn every_flip_and_truncation_of_a_stored_epub_avoids_library_text() {
    sweep(
        "epub_damage_tags::every_flip_and_truncation_of_a_stored_epub_avoids_library_text",
        "epub",
        OutputFormat::Markdown,
        &epub_bytes(CompressionMethod::Stored),
    );
}
