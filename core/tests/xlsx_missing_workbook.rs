use crate::common::options::options_for;
use crate::common::{convert_to, write_file};
use iqleb_core::{convert, OutputFormat};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

fn without_part(dir: &Path, part: &str) -> PathBuf {
    let csv = write_file(dir, "base.csv", "id,name\n1,a\n");
    let base = convert_to(&csv, OutputFormat::Xlsx);
    let mut source = zip::ZipArchive::new(std::fs::File::open(&base).unwrap()).unwrap();
    let target = dir.join("no_workbook.xlsx");
    let mut out = zip::ZipWriter::new(std::fs::File::create(&target).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    for index in 0..source.len() {
        let mut entry = source.by_index(index).unwrap();
        if entry.name().unwrap() == part {
            continue;
        }
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        out.start_file(entry.name().unwrap(), options).unwrap();
        out.write_all(&bytes).unwrap();
    }
    out.finish().unwrap();
    target
}

#[test]
fn a_package_without_the_workbook_part_names_the_file_and_the_part() {
    let dir = tempfile::tempdir().unwrap();
    let input = without_part(dir.path(), "xl/workbook.xml");
    let options = options_for(OutputFormat::Csv);
    let convert_error = convert(&input, &dir.path().join("o.csv"), &options, |_| {})
        .unwrap_err()
        .to_string();
    let inspect_error = iqleb_core::inspect(&input, None).unwrap_err().to_string();
    for message in [convert_error, inspect_error] {
        assert!(message.contains("no_workbook.xlsx"), "{message}");
        assert!(message.contains("xl/workbook.xml"), "{message}");
        assert!(!message.contains("Sheet index"), "{message}");
    }
}
