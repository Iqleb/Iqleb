use std::path::PathBuf;

use super::*;
use crate::inputs::plan_file_outputs;

const PROSE: &str = "Dear reader\nthis is plain prose\nwithout any delimiter\n";
const DELIMITED: &str = "a,b,c\n1,2,3\n4,5,6\n";

fn convert_note(content: &str, to: OutputFormat) -> (tempfile::TempDir, Result<PathBuf, String>) {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("note.txt");
    std::fs::write(&input, content).unwrap();
    let planned = plan_file_outputs(vec![input.clone()], to).unwrap();
    let outcome = convert_one(&input, &planned[0].1, to);
    (dir, outcome.result.map(|converted| converted.output))
}

#[test]
fn a_prose_txt_converts_to_markdown() {
    let (dir, result) = convert_note(PROSE, OutputFormat::Markdown);
    assert_eq!(result, Ok(dir.path().join("note.md")));
    let markdown = std::fs::read_to_string(dir.path().join("note.md")).unwrap();
    assert!(markdown.contains("Dear reader"), "{markdown}");
    assert!(markdown.contains("without any delimiter"), "{markdown}");
}

#[test]
fn a_prose_txt_converts_to_docx() {
    let (dir, result) = convert_note(PROSE, OutputFormat::Docx);
    assert_eq!(result, Ok(dir.path().join("note.docx")));
    let docx = std::fs::read(dir.path().join("note.docx")).unwrap();
    assert!(docx.starts_with(b"PK"), "{:?}", &docx[..docx.len().min(8)]);
}

#[test]
fn a_prose_txt_to_a_tabular_target_keeps_its_refusal() {
    for to in [OutputFormat::Parquet, OutputFormat::Csv] {
        let (dir, result) = convert_note(PROSE, to);
        assert_eq!(result, Err(strings::not_tabular_txt("note.txt")));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}

#[test]
fn a_delimited_txt_still_converts_to_a_tabular_target() {
    let (dir, result) = convert_note(DELIMITED, OutputFormat::Parquet);
    assert_eq!(result, Ok(dir.path().join("note.parquet")));
    let parquet = std::fs::read(dir.path().join("note.parquet")).unwrap();
    assert!(parquet.starts_with(b"PAR1"), "{:?}", &parquet[..4]);

    let (dir, result) = convert_note(DELIMITED, OutputFormat::Csv);
    assert_eq!(result, Ok(dir.path().join("note.csv")));
    assert_eq!(
        std::fs::read_to_string(dir.path().join("note.csv")).unwrap(),
        DELIMITED
    );
}
