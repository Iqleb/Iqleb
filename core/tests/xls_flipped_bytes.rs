use crate::common::options::options_for;
use iqleb_core::{convert, IqlebError, OutputFormat};
use std::path::Path;

pub(crate) fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
    .unwrap()
}

pub(crate) fn convert_bytes(bytes: &[u8]) -> Result<Vec<u8>, IqlebError> {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("book.xls");
    std::fs::write(&input, bytes).unwrap();
    let output = dir.path().join("out.csv");
    convert(&input, &output, &options_for(OutputFormat::Csv), |_| {})?;
    Ok(std::fs::read(output).unwrap())
}

#[test]
fn a_flip_in_the_shared_string_table_or_an_index_into_it_is_refused() {
    for (name, offset, bit, phrase) in [
        ("dialog-sheets/two_sheets.xls", 1789, 3, "LABELSST record"),
        (
            "xls/byte_order_marks_continued.xls",
            14909,
            0,
            "LABELSST record",
        ),
        ("xls/dense_block.xls", 1871, 1, "unique strings"),
        ("xls/dense_block.xls", 1805, 0, "unique strings"),
        ("xls/byte_order_marks.xls", 1541, 4, "unique strings"),
    ] {
        let mut bytes = fixture(name);
        bytes[offset] ^= 1 << bit;
        let message = convert_bytes(&bytes).unwrap_err().to_string();
        assert!(
            message.contains(phrase),
            "{name} {offset} bit {bit}: {message}"
        );
    }
}

fn assert_flips_never_change_the_text(
    name: &str,
    offsets: std::ops::Range<usize>,
    skipped: &[u16],
    phrase: &str,
    refusals: usize,
) {
    let original = fixture(name);
    let expected = convert_bytes(&original).unwrap();
    let first = offsets.start;
    let mut refused = 0;
    for offset in offsets {
        for bit in 0..8 {
            let mut bytes = original.clone();
            bytes[offset] ^= 1 << bit;
            if skipped.contains(&u16::from_le_bytes([bytes[first], bytes[first + 1]])) {
                continue;
            }
            match convert_bytes(&bytes) {
                Ok(text) => assert_eq!(text, expected, "byte {offset} bit {bit}"),
                Err(error) => {
                    refused += 1;
                    let message = error.to_string();
                    assert!(
                        message.contains(phrase),
                        "byte {offset} bit {bit}: {message}"
                    );
                }
            }
        }
    }
    assert_eq!(refused, refusals);
}

#[test]
fn a_flipped_bof_version_never_changes_the_text() {
    assert_flips_never_change_the_text(
        "xls/byte_order_marks.xls",
        516..518,
        &[0x0002, 0x0200, 0x0007, 0x0300, 0x0400],
        "first BOF record of the workbook stream",
        14,
    );
}

#[test]
fn a_flipped_sheet_name_length_never_changes_the_text() {
    assert_flips_never_change_the_text(
        "xls/byte_order_marks.xls",
        1429..1430,
        &[],
        "BOUNDSHEET record",
        8,
    );
}

#[test]
fn a_flipped_workbook_name_length_never_changes_the_text() {
    assert_flips_never_change_the_text(
        "xls/byte_order_marks_sheets.xls",
        5312..5314,
        &[],
        "expected XLS: its directory entry for the workbook stream",
        16,
    );
}
