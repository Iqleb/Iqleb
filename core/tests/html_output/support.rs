use crate::common::options::options_for;
pub use crate::common::rich::{document_of, image_block, text_paragraph, with_media};
use std::fs;
use std::path::Path;

use iqleb_core::rich_content::{write_html, Diagnostic, Document};
use iqleb_core::{convert, OutputFormat};
use tempfile::TempDir;

pub fn convert_to_html(name: &str, bytes: &[u8]) -> (String, Vec<Diagnostic>) {
    let directory = TempDir::new().unwrap();
    let input = directory.path().join(name);
    fs::write(&input, bytes).unwrap();
    let output = directory.path().join("out.html");
    convert_path(&input, &output)
}

pub fn convert_path(input: &Path, output: &Path) -> (String, Vec<Diagnostic>) {
    let options = options_for(OutputFormat::Html);
    let report = convert(input, output, &options, |_| {}).expect("the document converts to HTML");
    let diagnostics = report.document.expect("a document report").diagnostics;
    (fs::read_to_string(output).unwrap(), diagnostics)
}

pub fn render(document: &Document) -> String {
    write_html(document, "fallback")
        .expect("the document serializes")
        .html
}

pub fn count_of(diagnostics: &[Diagnostic], construct: &str) -> u64 {
    let diagnostic = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.construct == construct)
        .unwrap_or_else(|| panic!("no diagnostic for {construct}: {diagnostics:?}"));
    match diagnostic.reason.as_ref().unwrap().params.get("count") {
        Some(iqleb_core::rich_content::ReasonParam::Number(count)) => *count,
        other => panic!("no count on {construct}: {other:?}"),
    }
}

const VOID: [&str; 6] = ["meta", "br", "hr", "img", "link", "input"];

pub fn assert_well_formed(html: &str) {
    assert!(html.starts_with("<!DOCTYPE html>\n<html"), "doctype");
    assert!(html.ends_with("</body>\n</html>\n"), "ending");
    let mut stack: Vec<String> = Vec::new();
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        rest = &rest[start + 1..];
        let end = rest.find('>').expect("tag end");
        let tag = &rest[..end];
        rest = &rest[end + 1..];
        if tag.starts_with('!') {
            continue;
        }
        if let Some(name) = tag.strip_prefix('/') {
            assert_eq!(stack.pop().as_deref(), Some(name), "closing {name}");
            continue;
        }
        let name = tag.split([' ', '/']).next().unwrap();
        if name == "style" {
            let close = rest.find("</style>").expect("style end");
            rest = &rest[close..];
        }
        if !VOID.contains(&name) {
            stack.push(name.to_owned());
        }
    }
    assert!(stack.is_empty(), "unclosed {stack:?}");
}

pub fn assert_inert(html: &str) {
    let lowered = html.to_ascii_lowercase();
    for forbidden in [
        "<script",
        "<iframe",
        "<object",
        "<embed",
        "<link",
        "<base",
        "<form",
        "javascript:",
        "@import",
        "url(",
        "src=\"http",
        "src='http",
        "href=\"data:",
        "href=\"javascript",
        "<svg",
        "<style type",
        "srcdoc",
    ] {
        assert!(!lowered.contains(forbidden), "active content: {forbidden}");
    }
    for attribute in lowered.split('<').skip(1) {
        let tag = attribute.split('>').next().unwrap();
        if tag.starts_with("meta") || tag.starts_with("style") {
            continue;
        }
        assert!(
            !tag.split_whitespace().any(|word| word.starts_with("on")),
            "event handler in <{tag}>"
        );
    }
}

pub const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
pub const JPEG: &[u8] = &[0xff, 0xd8, 0xff];

pub fn signed(signature: &[u8], len: usize) -> Vec<u8> {
    let mut bytes = signature.to_vec();
    bytes.resize(len, 0);
    bytes
}
