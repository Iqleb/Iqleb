use crate::common::error_fields::refuse;
use crate::common::sqlite::{write_db, PEOPLE};
#[cfg(target_os = "linux")]
use crate::excel_legacy_allocation::valid_workbook;
use iqleb_core::{IqlebError, OutputFormat};

const LONGEST_CUT: usize = 120;

fn assert_refusal(error: &IqlebError, kind: &str, wording: &str) {
    let text = error.to_string();
    assert_eq!(error.kind(), kind, "{text}");
    assert!(text.contains(wording), "{text}");
    for library in [
        "file is not a database",
        "malformed",
        "Cfb error",
        "Invalid OLE",
    ] {
        assert!(!text.contains(library), "{text}");
    }
}

#[test]
fn a_sqlite_file_cut_at_any_length_gets_the_sentence_of_its_neighbours() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(dir.path(), "ok.db", PEOPLE);
    let bytes = std::fs::read(&db).unwrap();
    for length in 0..=LONGEST_CUT {
        let error = refuse(dir.path(), "cut.db", &bytes[..length], OutputFormat::Csv);
        match length {
            0 => assert_refusal(&error, "empty-input", ""),
            1..=15 => assert_refusal(&error, "invalid-data", "does not begin with SQLite's"),
            _ => assert_refusal(
                &error,
                "invalid-data",
                "expected a SQLite database: the file is shorter than its header says",
            ),
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn an_xls_file_cut_at_any_length_gets_the_sentence_of_its_neighbours() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = valid_workbook().bytes();
    for length in 0..=LONGEST_CUT {
        let error = refuse(dir.path(), "cut.xls", &bytes[..length], OutputFormat::Csv);
        match length {
            0 => assert_refusal(&error, "empty-input", ""),
            1..=3 => assert_refusal(
                &error,
                "invalid-data",
                "expected an Excel or ODS workbook: not a workbook",
            ),
            _ => assert_refusal(
                &error,
                "invalid-data",
                "expected XLS: its header is cut short",
            ),
        }
    }
}

#[test]
fn a_sqlite_header_cut_with_only_zeros_after_the_magic_is_still_shorter_than_its_header() {
    let dir = tempfile::tempdir().unwrap();
    for length in 16..100 {
        let mut bytes = b"SQLite format 3\0".to_vec();
        bytes.resize(length, 0);
        let error = refuse(dir.path(), "cut.db", &bytes, OutputFormat::Csv);
        assert_refusal(
            &error,
            "invalid-data",
            "the file is shorter than its header says",
        );
    }
}

#[test]
fn four_to_seven_bytes_that_start_like_a_compound_file_are_a_cut_header() {
    let dir = tempfile::tempdir().unwrap();
    for length in 5..8 {
        let mut bytes = vec![0xD0, 0xCF, 0x11, 0xE0];
        bytes.resize(length, 0xFF);
        let error = refuse(dir.path(), "cut.xls", &bytes, OutputFormat::Csv);
        assert_refusal(
            &error,
            "invalid-data",
            "expected XLS: its header is cut short",
        );
    }
}
