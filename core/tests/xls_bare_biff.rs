use crate::common;
use crate::common::csv_text::csv_text;

const EOF: [u8; 4] = [0x0A, 0x00, 0x00, 0x00];

fn refusal_of(bof: &[u8]) -> String {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = bof.to_vec();
    bytes.extend(EOF);
    let book = common::write_file(dir.path(), "book.xls", bytes);
    csv_text(&book).unwrap_err().to_string()
}

#[test]
fn a_bare_biff3_stream_is_refused_by_name() {
    let message = refusal_of(&[
        0x09, 0x02, 0x06, 0x00, 0x00, 0x00, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00,
    ]);
    assert!(
        message.contains("Excel 3.0 worksheet (BIFF3 without a compound file)"),
        "{message}"
    );
    assert!(
        message.contains("BIFF5") && message.contains("BIFF8"),
        "{message}"
    );
    assert!(!message.contains("not a workbook"), "{message}");
}

#[test]
fn a_bare_biff4_stream_is_refused_by_name() {
    let message = refusal_of(&[
        0x09, 0x04, 0x06, 0x00, 0x00, 0x00, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00,
    ]);
    assert!(
        message.contains("Excel 4.0 worksheet (BIFF4 without a compound file)"),
        "{message}"
    );
}

#[test]
fn a_bare_biff2_stream_is_refused_by_name() {
    let message = refusal_of(&[0x09, 0x00, 0x04, 0x00, 0x00, 0x00, 0x10, 0x00]);
    assert!(
        message.contains("Excel 2.x worksheet (BIFF2 without a compound file)"),
        "{message}"
    );
}

#[test]
fn a_bare_biff5_or_biff8_stream_is_refused_by_name() {
    let biff5 = refusal_of(&[0x09, 0x08, 0x08, 0x00, 0x00, 0x05, 0x10, 0x00, 0, 0, 0, 0]);
    assert!(biff5.contains("(BIFF5 without a compound file)"), "{biff5}");
    let biff8 = refusal_of(&[0x09, 0x08, 0x08, 0x00, 0x00, 0x06, 0x10, 0x00, 0, 0, 0, 0]);
    assert!(biff8.contains("(BIFF8 without a compound file)"), "{biff8}");
}

#[test]
fn bytes_that_only_resemble_a_bof_stay_not_a_workbook() {
    for bof in [
        &[0x09, 0x02, 0x07, 0x00, 0, 0, 0, 0][..],
        &[0x09, 0x04, 0x06][..],
        &[0x09, 0x06, 0x06, 0x00, 0, 0, 0x10, 0][..],
        &[0x09, 0x08, 0x08, 0x00, 0x00, 0x07, 0x10, 0x00][..],
    ] {
        assert!(refusal_of(bof).ends_with("not a workbook"), "{bof:?}");
    }
}
