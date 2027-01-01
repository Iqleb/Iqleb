use crate::common::packages::zip_part;
use crate::common::rich::table_document;
use std::fs;
use std::path::Path;

use iqleb_core::rich_content::{read_docx, write_docx, DocumentBlock, TextDirection};
use zip::ZipArchive;

fn written(direction: TextDirection) -> (tempfile::TempDir, std::path::PathBuf) {
    let directory = tempfile::tempdir().expect("test output directory");
    let output = directory.path().join("table.docx");
    write_docx(&table_document(direction), &output).expect("write fixture");
    (directory, output)
}

fn read_direction(package: &Path) -> TextDirection {
    let report = read_docx(package).expect("read back");
    report
        .document
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .find_map(|block| match block {
            DocumentBlock::Table(table) => Some(table.direction),
            _ => None,
        })
        .expect("a table")
}

#[test]
fn a_right_to_left_table_is_written_with_bidi_visual_before_its_width() {
    let (_directory, output) = written(TextDirection::RightToLeft);
    let xml = zip_part(&output, "word/document.xml");
    let visual = xml.find("<w:bidiVisual/>").expect("bidiVisual is written");
    assert!(xml.find("<w:tblStyle").unwrap() < visual);
    assert!(visual < xml.find("<w:tblW").unwrap());
    assert_eq!(read_direction(&output), TextDirection::RightToLeft);
}

#[test]
fn a_left_to_right_table_is_written_without_bidi_visual() {
    let (_directory, output) = written(TextDirection::LeftToRight);
    assert!(!zip_part(&output, "word/document.xml").contains("bidiVisual"));
    assert_eq!(read_direction(&output), TextDirection::LeftToRight);
}

#[test]
fn bidi_visual_switched_off_reads_as_left_to_right() {
    let (_directory, output) = written(TextDirection::RightToLeft);
    let xml = zip_part(&output, "word/document.xml")
        .replace("<w:bidiVisual/>", "<w:bidiVisual w:val=\"0\"/>");
    let directory = tempfile::tempdir().expect("test output directory");
    let changed = directory.path().join("changed.docx");
    let mut source = ZipArchive::new(fs::File::open(&output).unwrap()).unwrap();
    let mut target = zip::ZipWriter::new(fs::File::create(&changed).unwrap());
    for index in 0..source.len() {
        let mut file = source.by_index(index).unwrap();
        let name = file.name().unwrap().to_string();
        target
            .start_file(&name, zip::write::SimpleFileOptions::default())
            .unwrap();
        if name == "word/document.xml" {
            std::io::Write::write_all(&mut target, xml.as_bytes()).unwrap();
        } else {
            std::io::copy(&mut file, &mut target).unwrap();
        }
    }
    target.finish().unwrap();
    assert_eq!(read_direction(&changed), TextDirection::LeftToRight);
}
