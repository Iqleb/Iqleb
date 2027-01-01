use crate::orc_hardening_support::{assert_damaged, convert_to_text, staged};
use iqleb_core::{inspect, OutputFormat};
use std::path::PathBuf;

const FOLDER: &str = "stream-sets";
const NAME: &str = "all_kinds.orc";

fn edited(dir: &std::path::Path, offset: usize, from: u8, to: u8) -> PathBuf {
    let path = staged(FOLDER, NAME, dir);
    let mut bytes = std::fs::read(&path).expect("read fixture");
    assert_eq!(bytes[offset], from, "fixture byte at {offset}");
    bytes[offset] = to;
    std::fs::write(&path, bytes).expect("write edited fixture");
    path
}

#[test]
fn the_unmodified_file_converts_with_every_column_intact() {
    let dir = tempfile::tempdir().expect("create scratch directory");
    let csv = convert_to_text(&staged(FOLDER, NAME, dir.path()), OutputFormat::Csv).unwrap();
    let mut rows = csv.lines();
    assert_eq!(rows.next(), Some("id,name,f,b,d,ts,dec,bin"));
    assert_eq!(
        rows.next(),
        Some("0,,0.0,true,2020-01-01,2021-01-01T00:00:00,0.00,base64:AAE=")
    );
    assert_eq!(
        rows.next(),
        Some("1,name_1,1.5,false,2020-01-02,2021-01-01T00:00:01,0.01,base64:AQI=")
    );
    assert_eq!(csv.lines().count(), 31);
}

#[test]
fn an_edited_type_or_stream_entry_is_refused() {
    for (what, offset, from, to) in [
        (
            "a double column stream turned into another kind",
            877,
            8,
            24,
        ),
        ("a stripe stream length changed by one", 939, 4, 5),
        ("a decimal type turned into a struct", 1313, 14, 12),
        ("a footer subtype id pointing backwards", 1318, 48, 16),
        ("a binary type turned into a struct", 1323, 8, 12),
        (
            "a double data stream turned into a present stream",
            878,
            1,
            0,
        ),
        (
            "a string data stream turned into a present stream",
            869,
            1,
            0,
        ),
        (
            "a binary data stream turned into a present stream",
            943,
            1,
            0,
        ),
    ] {
        let dir = tempfile::tempdir().expect("create scratch directory");
        let path = edited(dir.path(), offset, from, to);
        let converted = convert_to_text(&path, OutputFormat::Csv).expect_err(what);
        assert_damaged(&converted, what);
        assert_damaged(&inspect(&path, None).expect_err(what), what);
    }
}

#[test]
fn compressed_files_convert_to_the_same_rows_as_the_uncompressed_file() {
    let dir = tempfile::tempdir().expect("create scratch directory");
    let plain = convert_to_text(&staged(FOLDER, NAME, dir.path()), OutputFormat::Csv).unwrap();
    for name in ["all_kinds_zlib.orc", "all_kinds_snappy.orc"] {
        let dir = tempfile::tempdir().expect("create scratch directory");
        let csv = convert_to_text(&staged(FOLDER, name, dir.path()), OutputFormat::Csv).unwrap();
        assert_eq!(csv, plain, "{name}");
    }
}

#[test]
fn numeric_columns_that_are_null_in_every_row_convert_as_blank_cells() {
    for name in ["all_null_numbers_none.orc", "all_null_numbers_zlib.orc"] {
        let dir = tempfile::tempdir().expect("create scratch directory");
        let csv = convert_to_text(&staged(FOLDER, name, dir.path()), OutputFormat::Csv).unwrap();
        let mut rows = csv.lines();
        assert_eq!(rows.next(), Some("id,f,d,dec"), "{name}");
        assert_eq!(rows.next(), Some("0,,,"), "{name}");
        assert_eq!(csv.lines().count(), 31, "{name}");
    }
}

#[test]
fn rows_that_are_null_at_the_root_convert_as_blank_cells() {
    let dir = tempfile::tempdir().expect("create scratch directory");
    let csv = convert_to_text(
        &staged(FOLDER, "all_null_root.orc", dir.path()),
        OutputFormat::Csv,
    )
    .unwrap();
    assert_eq!(csv.lines().next(), Some("id,f"));
    assert_eq!(csv.lines().nth(1), Some(","));
    assert_eq!(csv.lines().count(), 31);
}
