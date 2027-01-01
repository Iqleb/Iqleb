use iqleb_core::{convert, ConvertOptions, OutputFormat};
use std::io::Write;
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8"?><manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.2"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.spreadsheet"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>"#;

pub fn package(
    dir: &Path,
    name: &str,
    method: CompressionMethod,
    parts: &[(&str, &[u8])],
) -> PathBuf {
    let path = dir.join(name);
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    zip.start_file("mimetype", stored).unwrap();
    zip.write_all(b"application/vnd.oasis.opendocument.spreadsheet")
        .unwrap();
    let options = SimpleFileOptions::default().compression_method(method);
    for (part, bytes) in [("META-INF/manifest.xml", MANIFEST.as_bytes())]
        .iter()
        .chain(parts)
    {
        zip.start_file(*part, options).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
    path
}

pub fn stored(dir: &Path, name: &str, content: impl AsRef<[u8]>) -> PathBuf {
    let parts = [("content.xml", content.as_ref())];
    package(dir, name, CompressionMethod::Stored, &parts)
}

pub fn deflated(dir: &Path, name: &str, content: impl AsRef<[u8]>) -> PathBuf {
    let parts = [("content.xml", content.as_ref())];
    package(dir, name, CompressionMethod::Deflated, &parts)
}

pub fn document(tables: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.2"><office:body><office:spreadsheet>{tables}</office:spreadsheet></office:body></office:document-content>"#
    )
}

pub fn ods_with_body(dir: &Path, body: &str) -> PathBuf {
    let content = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.2">
  <office:body>
    <office:spreadsheet>
{body}
    </office:spreadsheet>
  </office:body>
</office:document-content>"#
    );
    stored(dir, "book.ods", content)
}

pub fn jsonl(book: &Path) -> Result<String, String> {
    let output = book.with_extension("jsonl");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    convert(book, &output, &options, |_| {}).map_err(|error| error.to_string())?;
    Ok(std::fs::read_to_string(output).unwrap())
}
