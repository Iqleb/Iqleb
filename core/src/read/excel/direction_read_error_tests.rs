use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use super::direction::right_to_left;
use crate::format::{InputFormat, OutputFormat};
use crate::shared_archive::{open, reporting_failed_reads, READS_LEFT};
use crate::{convert, ConvertOptions, IqlebError};

fn direction(path: &Path, reads: i64) -> (Result<bool, IqlebError>, bool) {
    let format = InputFormat::from_path(path).unwrap();
    READS_LEFT.set(reads);
    let found = right_to_left(path, format, None);
    (found, READS_LEFT.replace(i64::MAX) < 0)
}

fn workbooks(dir: &Path) -> Vec<PathBuf> {
    let table = dir.join("table.csv");
    std::fs::write(&table, "id,name\n1,Amina\n2,Omar\n").unwrap();
    let mut books = vec![
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/chart-sheets/charted.xlsb")
    ];
    for to in [OutputFormat::Xlsx, OutputFormat::Ods] {
        let book = table.with_extension(to.extension());
        let options = ConvertOptions {
            to,
            ..Default::default()
        };
        convert(&table, &book, &options, |_| {}).unwrap();
        books.push(book);
    }
    books
}

#[test]
fn every_read_error_in_the_direction_check_of_a_zip_workbook_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let reason = std::io::Error::from_raw_os_error(5).to_string();
    for book in workbooks(dir.path()) {
        let mut reads = 0;
        while let (found, true) = direction(&book, reads) {
            let Err(error) = found else {
                panic!("{} ignored failed read {reads}", book.display());
            };
            assert_eq!(error.kind(), "read-failed", "{reads}: {error}");
            let text = error.to_string();
            assert!(
                text.contains(&*book.to_string_lossy()) && text.contains(&reason),
                "{reads}: {text}"
            );
            reads += 1;
        }
        assert!(reads > 0, "{} reads nothing", book.display());
        assert!(!direction(&book, i64::MAX).0.unwrap());
    }
}

#[test]
fn a_damaged_sheet_part_counts_as_left_to_right() {
    let dir = tempfile::tempdir().unwrap();
    let parts = ["xl/worksheets/sheet1.bin", "xl/worksheets/sheet1.xml"];
    for (book, part) in workbooks(dir.path()).iter().zip(parts) {
        let mut archive = open(book).unwrap();
        let start = archive.by_name(part).unwrap().data_start().unwrap() as usize;
        let mut bytes = std::fs::read(book).unwrap();
        bytes[start..start + 16].fill(0xFF);
        let damaged = dir
            .path()
            .join("damaged")
            .with_extension(book.extension().unwrap());
        std::fs::write(&damaged, bytes).unwrap();
        assert!(!direction(&damaged, i64::MAX).0.unwrap(), "{part}");
    }
}

#[test]
fn an_offset_beyond_the_file_is_not_a_read_error() {
    let dir = tempfile::tempdir().unwrap();
    let book = &workbooks(dir.path())[0];
    let mut file = open(book).unwrap().into_inner();
    file.seek(SeekFrom::Start(1 << 63)).unwrap();
    let outcome = reporting_failed_reads(book, || {
        drop(file.read(&mut [0]));
        Ok(())
    });
    outcome.unwrap();
}

#[test]
fn a_read_error_before_the_check_is_not_reported_by_it() {
    let dir = tempfile::tempdir().unwrap();
    let book = &workbooks(dir.path())[0];
    READS_LEFT.set(0);
    assert!(open(book).is_err());
    READS_LEFT.set(i64::MAX);
    assert!(!direction(book, i64::MAX).0.unwrap());
}
