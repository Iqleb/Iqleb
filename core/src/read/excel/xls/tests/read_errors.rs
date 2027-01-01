use super::super::source::{INTERRUPT_NEXT_READ, READS_LEFT};
use super::*;
use crate::cancel::ConversionCancellation;
use crate::format::{InputFormat, OutputFormat};
use crate::read::excel::{direction, open_by_content};
use std::path::PathBuf;

const OS_ERROR: i32 = 5;

struct Unlimited;

impl Drop for Unlimited {
    fn drop(&mut self) {
        READS_LEFT.set(u64::MAX);
    }
}

fn with_reads<T>(reads: u64, body: impl FnOnce() -> T) -> T {
    let _restore = Unlimited;
    READS_LEFT.set(reads);
    body()
}

fn fixture(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/xls");
    std::fs::read(path.join(name)).unwrap()
}

fn patched(mut bytes: Vec<u8>, record: [u8; 4], value: u16) -> Vec<u8> {
    let at = bytes
        .windows(4)
        .position(|window| window == record)
        .expect("the fixture holds the record");
    bytes[at + 4..at + 6].copy_from_slice(&value.to_le_bytes());
    bytes
}

fn repaired_book() -> Vec<u8> {
    let bytes = patched(fixture("plain.xls"), [0x42, 0, 2, 0], 1252);
    patched(bytes, [0x22, 0, 2, 0], 1)
}

fn stored(dir: &tempfile::TempDir, bytes: &[u8]) -> PathBuf {
    let path = dir.path().join("book.xls");
    std::fs::write(&path, bytes).unwrap();
    path
}

fn every_read_error_is_reported<T>(
    path: &Path,
    site: &str,
    call: impl Fn() -> Result<T, IqlebError>,
) {
    let mut reads = 0;
    while let Err(error) = with_reads(reads, &call) {
        assert_eq!(error.kind(), "read-failed", "{site} read {reads}: {error}");
        let text = error.to_string();
        let reason = std::io::Error::from_raw_os_error(OS_ERROR).to_string();
        assert!(
            text.contains(&*path.to_string_lossy()) && text.contains(&reason),
            "{site} read {reads}: {error}"
        );
        reads += 1;
    }
    let needed = u64::MAX
        - with_reads(u64::MAX, || {
            call().map(drop).unwrap();
            READS_LEFT.get()
        });
    assert!(needed > 0, "{site} reads nothing");
    assert_eq!(reads, needed, "{site} ignored a read error");
}

#[test]
fn the_guard_reports_a_read_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = stored(&dir, &fixture("dense_block.xls"));
    every_read_error_is_reported(&path, "guard", || guard::check(&path, u64::MAX));
}

#[test]
fn the_repair_plan_and_the_copy_report_a_read_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = stored(&dir, &repaired_book());
    let repaired = normalized(&path, &Budget::new(&path, u64::MAX)).unwrap();
    assert!(repaired.is_some(), "the workbook needs a repaired copy");
    every_read_error_is_reported(&path, "repair", || {
        normalized(&path, &Budget::new(&path, u64::MAX))
    });
}

#[test]
fn opening_a_workbook_reports_a_read_error_in_every_pass() {
    let books = [
        ("repaired 1904", repaired_book()),
        ("long strings", fixture("byte_order_marks_continued.xls")),
        ("sheet names", fixture("byte_order_marks_sheets.xls")),
    ];
    for (name, bytes) in books {
        let dir = tempfile::tempdir().unwrap();
        let path = stored(&dir, &bytes);
        every_read_error_is_reported(&path, name, || {
            open_by_content(
                &path,
                InputFormat::Xls,
                None,
                &ConversionCancellation::new(),
            )
            .map(drop)
        });
    }
}

#[test]
fn the_sheet_direction_reports_a_read_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = stored(&dir, &repaired_book());
    every_read_error_is_reported(&path, "direction", || {
        direction::right_to_left(&path, InputFormat::Xls, None)
    });
}

#[test]
fn a_table_pdf_reports_a_read_error_in_the_direction_pass() {
    let dir = tempfile::tempdir().unwrap();
    let path = stored(&dir, &repaired_book());
    let output = dir.path().join("book.pdf");
    let options = crate::ConvertOptions {
        to: OutputFormat::Pdf,
        ..Default::default()
    };
    every_read_error_is_reported(&path, "table PDF", || {
        crate::convert(&path, &output, &options, |_| {})
    });
}

#[test]
fn an_interrupted_read_is_tried_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = stored(&dir, &repaired_book());
    INTERRUPT_NEXT_READ.set(true);
    let repaired = normalized(&path, &Budget::new(&path, u64::MAX)).unwrap();
    assert!(!INTERRUPT_NEXT_READ.get(), "no read was interrupted");
    assert!(repaired.is_some(), "the workbook needs a repaired copy");
}

#[test]
fn a_cut_workbook_is_damage_and_not_a_read_error() {
    let whole = fixture("dense_block.xls");
    let dir = tempfile::tempdir().unwrap();
    for length in [600, 1024, whole.len() / 2] {
        let path = stored(&dir, &whole[..length]);
        let error = guard::check(&path, u64::MAX).unwrap_err();
        assert_eq!(error.kind(), "invalid-data", "{length} bytes: {error}");
    }
}
