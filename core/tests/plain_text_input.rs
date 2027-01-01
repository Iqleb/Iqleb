use crate::common::options::options_for;
use crate::common::{convert_to, inspect, write_file};
use iqleb_core::{convert, Family, OutputFormat};

const DESIGN: &str = "Iqleb — Design specification\n\
    Colors, typography, and spacing.\n\
    The \"primary\" action stays prominent.\n\
    Use \"Material Design,\" then \"Material You,\" as references.\n\
    Say \"yes\" or \"no\", then continue.\n";

#[test]
fn prose_with_quotes_and_commas_is_a_document() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "DESIGN (1).txt", DESIGN);

    let info = inspect(&input);

    assert_eq!(info.family, Family::Document);
    assert!(info.columns.is_empty());
    let preview = info.document.expect("document inspection").text_preview;
    assert!(preview.contains("Design specification"), "{preview}");
    assert!(preview.contains("\"Material Design,\""), "{preview}");
}

#[test]
fn prose_converts_to_docx_and_markdown() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "DESIGN (1).txt", DESIGN);

    let docx = convert_to(&input, OutputFormat::Docx);
    assert!(std::fs::read(docx).unwrap().starts_with(b"PK"));

    let markdown = convert_to(&input, OutputFormat::Markdown);
    let text = std::fs::read_to_string(markdown).unwrap();
    assert!(text.contains("Design specification"), "{text}");
    assert!(text.contains("Say"), "{text}");
}

#[test]
fn prose_converted_to_a_table_target_is_read_as_delimited_text() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "notes.txt", DESIGN);
    let options = options_for(OutputFormat::Csv);

    let error = convert(&input, &dir.path().join("notes.csv"), &options, |_| {})
        .expect_err("ragged prose is not a table");

    assert_ne!(error.kind(), "unsupported-conversion");
}

#[test]
fn delimited_text_stays_tabular() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "table.txt",
        "name,note\nAda,\"quoted, ok\"\nBob,plain\n",
    );

    let info = inspect(&input);

    assert_eq!(info.family, Family::Tabular);
    assert_eq!(info.columns.len(), 2);
    convert_to(&input, OutputFormat::Parquet);
}
