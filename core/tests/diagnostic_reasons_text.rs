use crate::common::options::options_for;
use std::collections::BTreeSet;
use std::fs;

use crate::common::reason_locales::assert_reasons;
use iqleb_core::{convert, OutputFormat};
use tempfile::TempDir;

fn convert_document(
    name: &str,
    bytes: &[u8],
    to: OutputFormat,
) -> Vec<iqleb_core::rich_content::Diagnostic> {
    let directory = TempDir::new().unwrap();
    let input = directory.path().join(name);
    fs::write(&input, bytes).unwrap();
    let output = directory.path().join("out").with_extension(to.extension());
    let options = options_for(to);
    convert(&input, &output, &options, |_| {})
        .expect("the document converts")
        .document
        .expect("a document report")
        .diagnostics
}

#[test]
fn every_text_reason_id_is_produced_and_translated() {
    let mut seen = BTreeSet::new();
    let plain = convert_document(
        "control.txt",
        b"plain\x0b text\x01 with\r\nCRLF\r\nand control \x0c\n",
        OutputFormat::Docx,
    );
    assert_reasons(&plain, &mut seen);
    let ids: BTreeSet<_> = plain
        .iter()
        .filter_map(|diagnostic| diagnostic.reason.as_ref())
        .map(|reason| reason.id.as_str())
        .collect();
    assert!(ids.contains("text-control-removed"), "{ids:?}");

    let flattened = convert_document("page.md", b"# Title\n\ntext\n", OutputFormat::PlainText);
    assert_reasons(&flattened, &mut seen);
    assert!(seen.contains("text-document-formatting-flattened"));
}
