pub(super) use crate::common::rich::{
    blocks, diagnostic_constructs, paragraph_texts, paragraphs, tables, text, PNG,
};
use iqleb_core::rich_content::{read_odt, Document, OdtReadError, SimpleTable};
use std::io::Write;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

pub(super) const GIF: &[u8] = b"GIF89a\x01\x00\x01\x00\x00\x00\x00;";

const MIMETYPE: &str = "application/vnd.oasis.opendocument.text";

const NAMESPACES: &str = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" \
xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" \
xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" \
xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" \
xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" \
xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" \
xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\" \
xmlns:script=\"urn:oasis:names:tc:opendocument:xmlns:script:1.0\" \
xmlns:dc=\"http://purl.org/dc/elements/1.1/\" \
xmlns:xlink=\"http://www.w3.org/1999/xlink\"";

pub(super) struct Package {
    pub(super) mimetype: String,
    pub(super) content: String,
    pub(super) styles: Option<String>,
    pub(super) meta: Option<String>,
    pub(super) manifest: Option<String>,
    pub(super) extra: Vec<(String, Vec<u8>)>,
}

pub(super) fn content(automatic: &str, body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-content {NAMESPACES} office:version=\"1.3\"><office:automatic-styles>{automatic}</office:automatic-styles><office:body><office:text>{body}</office:text></office:body></office:document-content>"
    )
}

pub(super) fn styles(named: &str, masters: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-styles {NAMESPACES} office:version=\"1.3\"><office:styles>{named}</office:styles><office:master-styles>{masters}</office:master-styles></office:document-styles>"
    )
}

pub(super) fn meta(fields: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-meta {NAMESPACES} office:version=\"1.3\"><office:meta>{fields}</office:meta></office:document-meta>"
    )
}

pub(super) fn manifest(entries: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.3\"><manifest:file-entry manifest:full-path=\"/\" manifest:media-type=\"{MIMETYPE}\"/><manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/>{entries}</manifest:manifest>"
    )
}

impl Package {
    pub(super) fn new(content: String) -> Self {
        Self {
            mimetype: MIMETYPE.to_owned(),
            content,
            styles: None,
            meta: None,
            manifest: Some(manifest("")),
            extra: Vec::new(),
        }
    }

    pub(super) fn body(automatic: &str, body: &str) -> Self {
        Self::new(content(automatic, body))
    }

    pub(super) fn with_extra(mut self, name: &str, bytes: impl Into<Vec<u8>>) -> Self {
        self.extra.push((name.to_owned(), bytes.into()));
        self
    }

    pub(super) fn bytes(&self) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let stored = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        let deflated = zip::write::SimpleFileOptions::default();
        writer.start_file("mimetype", stored).expect("mimetype");
        writer.write_all(self.mimetype.as_bytes()).expect("write");
        let mut put = |name: &str, bytes: &[u8]| {
            writer.start_file(name, deflated).expect("start entry");
            writer.write_all(bytes).expect("write entry");
        };
        put("content.xml", self.content.as_bytes());
        if let Some(styles) = &self.styles {
            put("styles.xml", styles.as_bytes());
        }
        if let Some(meta) = &self.meta {
            put("meta.xml", meta.as_bytes());
        }
        if let Some(manifest) = &self.manifest {
            put("META-INF/manifest.xml", manifest.as_bytes());
        }
        for (name, bytes) in &self.extra {
            put(name, bytes);
        }
        writer.finish().expect("finish").into_inner()
    }

    pub(super) fn write(&self, dir: &Path) -> PathBuf {
        let path = dir.join("document.odt");
        std::fs::write(&path, self.bytes()).expect("write odt");
        path
    }

    pub(super) fn read(&self) -> Result<Document, OdtReadError> {
        let dir = TempDir::new().expect("tempdir");
        read_odt(&self.write(dir.path())).map(|report| report.document)
    }
}

pub(super) fn read_body(body: &str) -> Document {
    Package::body("", body).read().expect("read odt")
}

pub(super) fn read_with(automatic: &str, body: &str) -> Document {
    Package::body(automatic, body).read().expect("read odt")
}

pub(super) fn refusal(package: &Package) -> (&'static str, String) {
    match package.read().expect_err("the document must be refused") {
        OdtReadError::Refused {
            code,
            stage,
            message,
            ..
        } => (code, format!("{stage}: {message}")),
        other => panic!("unexpected error {other}"),
    }
}

pub(super) fn cell_texts(table: &SimpleTable) -> Vec<Vec<String>> {
    table
        .rows
        .iter()
        .map(|row| {
            row.cells
                .iter()
                .map(|cell| {
                    cell.paragraphs
                        .iter()
                        .map(text)
                        .collect::<Vec<_>>()
                        .join("|")
                })
                .collect()
        })
        .collect()
}
