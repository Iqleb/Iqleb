use super::super::work_count;
use super::super::workbook::{all_sheet_parts, workbook_sheet_list};
use crate::test_support::Lcg;
use std::io::Write;

fn xlsx_reader_family(seed: u64, scale: usize) -> (String, String) {
    let mut rng = Lcg(seed);
    let target = format!(
        "worksheets/{}.xml",
        "a".repeat(scale * 8 + rng.next() as usize % 64)
    );
    let sheets: String = (0..scale)
        .map(|n| format!(r#"<sheet name="S{n}" sheetId="{n}" r:id="rId1"/>"#))
        .collect();
    let workbook = format!("<workbook><sheets>{sheets}</sheets></workbook>");
    let rels =
        format!(r#"<Relationships><Relationship Id="rId1" Target="{target}"/></Relationships>"#);
    (workbook, rels)
}

fn package(workbook: &str, rels: &str) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    for (name, body) in [
        ("xl/workbook.xml", workbook),
        ("xl/_rels/workbook.xml.rels", rels),
    ] {
        zip.start_file(name, opts).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn written_package(seed: u64, scale: usize) -> (tempfile::TempDir, std::path::PathBuf) {
    let (workbook, rels) = xlsx_reader_family(seed, scale);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.xlsx");
    std::fs::write(&path, package(&workbook, &rels)).unwrap();
    (dir, path)
}

fn sheet_parts_steps(seed: u64, scale: usize) -> usize {
    let (_dir, path) = written_package(seed, scale);
    work_count::take();
    all_sheet_parts(&path);
    work_count::take()
}

fn sheet_list_steps(seed: u64, scale: usize) -> usize {
    let (_dir, path) = written_package(seed, scale);
    work_count::take();
    let _ = workbook_sheet_list(&path);
    work_count::take()
}

#[test]
fn sheet_parts_work_is_linear_in_the_sheet_count() {
    for seed in 1..=3 {
        let (small, large) = (sheet_parts_steps(seed, 64), sheet_parts_steps(seed, 512));
        assert!(
            large <= 8 * small + 8192,
            "seed {seed}: {small} then {large}"
        );
    }
}

#[test]
fn workbook_sheet_list_work_is_linear_in_the_sheet_count() {
    for seed in 1..=3 {
        let (small, large) = (sheet_list_steps(seed, 64), sheet_list_steps(seed, 512));
        assert!(
            large <= 8 * small + 8192,
            "seed {seed}: {small} then {large}"
        );
    }
}
