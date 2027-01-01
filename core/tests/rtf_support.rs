pub use crate::common::rich::{blocks, diagnostic, paragraphs, tables, text};
use std::path::PathBuf;

use iqleb_core::rich_content::{read_rtf_bytes, Document};

pub fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fuzz/corpus/rtf_import")
        .join(format!("{name}.rtf"));
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

pub fn read(name: &str) -> Document {
    read_rtf_bytes(&fixture(name))
        .unwrap_or_else(|error| panic!("{name}: {error}"))
        .document
}

pub fn count(document: &Document, construct: &str) -> u64 {
    use iqleb_core::rich_content::ReasonParam;
    let reason = diagnostic(document, construct)
        .unwrap_or_else(|| panic!("no {construct} diagnostic in {:?}", document.diagnostics))
        .reason
        .as_ref()
        .expect("reason");
    match reason.params["count"] {
        ReasonParam::Number(count) => count,
        ReasonParam::Text(_) => panic!("count is text"),
    }
}
