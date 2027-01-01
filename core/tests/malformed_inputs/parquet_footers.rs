use super::support::*;
use crate::common::options::options_for;
use iqleb_core::{convert, OutputFormat};

#[test]
fn a_parquet_page_declaring_more_bytes_than_its_chunk_holds_must_not_panic() {
    let mut bytes = seed("parquet_read", "people");
    for (offset, value) in [(430, 0xf6u8), (794, 0x14), (1076, 0x32)] {
        bytes[offset] = value;
    }
    let case = place(&bytes, "parquet");
    let out = case.path.with_extension("out.csv");
    let options = options_for(OutputFormat::Csv);
    match convert(&case.path, &out, &options, |_| {}) {
        Ok(_) => {}
        Err(e) => assert!(!e.kind().is_empty(), "unclassified error"),
    }
}

#[test]
fn a_parquet_footer_declaring_more_row_groups_than_the_file_holds_must_not_abort() {
    let mut bytes = seed("parquet_read", "people");
    assert_eq!(
        bytes[636], 0x1C,
        "row_groups list header moved — recompute the offset"
    );
    bytes.splice(636..637, [0xFCu8, 0xC0, 0x84, 0xD6, 0x17]);
    let new_len: u32 = 612;
    let trailer_len_start = bytes.len() - 8;
    bytes[trailer_len_start..trailer_len_start + 4].copy_from_slice(&new_len.to_le_bytes());

    let case = place(&bytes, "parquet");
    let out = case.path.with_extension("out.csv");
    let options = options_for(OutputFormat::Csv);
    match convert(&case.path, &out, &options, |_| {}) {
        Ok(_) => panic!(
            "50,000,000 declared row groups cannot fit in this file — a successful \
             conversion means the SEC-6 guard failed to reject it"
        ),
        Err(e) => assert_eq!(
            e.kind(),
            "invalid-data",
            "must be the SEC-6 guard's rejection"
        ),
    }
}

#[test]
fn a_resync_double_in_the_footer_panics_try_new_with_the_guard_removed() {
    let bytes = seed("parquet_read", "metadata_walk_resync_double");
    let case = place(&bytes, "parquet");
    let out = case.path.with_extension("out.csv");
    let options = options_for(OutputFormat::Csv);
    match convert(&case.path, &out, &options, |_| {}) {
        Ok(report) => panic!(
            "resync-double footer must not be accepted — try_new should have been caught by \
             guarded() and converted, but the conversion reported {} rows",
            report.rows
        ),
        Err(e) => assert_eq!(
            e.kind(),
            "invalid-data",
            "must be guarded()'s conversion of the read_double panic, got: {e}"
        ),
    }
}
