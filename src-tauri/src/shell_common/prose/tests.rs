use iqleb_core::{CsvOptions, OutputFormat};

use super::*;

fn txt(content: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("p.txt"), content).unwrap();
    dir
}

fn check(content: &str, to: OutputFormat) -> bool {
    let dir = txt(content);
    is_prose_document(&dir.path().join("p.txt"), &CsvOptions::default(), to)
}

const PROSE: &str = "Dear reader\nthis is plain prose\nwithout any delimiter\n";
const DELIMITED: &str = "a,b,c\n1,2,3\n4,5,6\n";

#[test]
fn prose_txt_is_a_document_for_document_targets() {
    assert!(check(PROSE, OutputFormat::Markdown));
    assert!(check(PROSE, OutputFormat::Docx));
}

#[test]
fn prose_txt_is_not_a_document_for_tabular_targets() {
    assert!(!check(PROSE, OutputFormat::Parquet));
}

#[test]
fn delimited_txt_stays_tabular_for_tabular_targets() {
    assert!(!check(DELIMITED, OutputFormat::Parquet));
}
