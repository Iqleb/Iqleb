use crate::common::options::options_for;
use std::fs;
use std::path::Path;

use iqleb_core::{
    convert, convert_to_writer, ConvertOptions, DocumentConversionFidelity, OutputFormat,
};
use tempfile::TempDir;

const ASCIIDOC: &str =
    "= Guide\n\nText with *strong* and _em_.\n\n* one\n* two\n\ninclude::other.adoc[]\n";
const RST: &str =
    "Guide\n=====\n\nText with **strong** and *em*.\n\n- one\n- two\n\n.. include:: other.rst\n";

fn options() -> ConvertOptions {
    options_for(OutputFormat::Html)
}

fn file_and_stdout(directory: &Path, name: &str, source: &str) -> (String, String, bool) {
    let input = directory.join(name);
    fs::write(&input, source).unwrap();
    let output = directory.join(format!("{name}.html"));
    let report = convert(&input, &output, &options(), |_| {}).unwrap();
    let document = report.document.unwrap();
    assert_eq!(
        document.fidelity,
        DocumentConversionFidelity::HtmlSemanticReadable
    );
    let mut written = Vec::new();
    convert_to_writer(&input, &options(), &mut written, |_| {}).unwrap();
    (
        fs::read_to_string(output).unwrap(),
        String::from_utf8(written).unwrap(),
        document
            .diagnostics
            .iter()
            .any(|d| d.construct == "include directive"),
    )
}

#[test]
fn asciidoc_and_restructuredtext_write_the_same_bytes_to_a_file_and_standard_output() {
    let directory = TempDir::new().unwrap();
    for (name, source) in [("guide.adoc", ASCIIDOC), ("guide.rst", RST)] {
        let (file, stdout, _) = file_and_stdout(directory.path(), name, source);
        assert_eq!(file, stdout, "{name}");
        assert!(file.contains("<title>Guide</title>"), "{name}");
        assert!(file.contains("<strong>strong</strong>"), "{name}");
        assert!(file.contains("<li"), "{name}");
    }
}

#[test]
fn constructs_the_readers_drop_are_counted_in_the_report() {
    let directory = TempDir::new().unwrap();
    for (name, source) in [("guide.adoc", ASCIIDOC), ("guide.rst", RST)] {
        let (_, _, counted) = file_and_stdout(directory.path(), name, source);
        assert!(counted, "{name}");
    }
}
