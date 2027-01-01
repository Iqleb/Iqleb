use std::path::Path;

use super::{CopiedText, MAX_RESOLVED_TEXT_RATIO, MIN_RESOLVED_TEXT_BYTES};
use crate::IqlebError;

#[test]
fn copied_text_at_the_floor_passes_and_one_byte_more_is_refused() {
    let mut copied = CopiedText::new(Path::new("t.dbf"), "repeated memo blocks", 1);
    assert!(copied.add(MIN_RESOLVED_TEXT_BYTES).is_ok());
    match copied.add(1) {
        Err(IqlebError::DecompressionBomb {
            expanded, limit, ..
        }) => {
            assert_eq!(limit, "1.0 GiB");
            assert!(
                expanded.starts_with(
                    "more than 1.0 GiB of cell text copied from repeated memo blocks, "
                ),
                "{expanded}"
            );
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn copied_text_at_the_ratio_passes_and_one_byte_more_is_refused() {
    let file_len = MIN_RESOLVED_TEXT_BYTES / MAX_RESOLVED_TEXT_RATIO * 2;
    let mut copied = CopiedText::new(Path::new("t.dta"), "repeated long strings", file_len);
    assert!(copied.add(file_len * MAX_RESOLVED_TEXT_RATIO).is_ok());
    assert!(matches!(
        copied.add(1),
        Err(IqlebError::DecompressionBomb { .. })
    ));
}

#[test]
fn copied_text_of_an_empty_file_names_the_factor_against_one_byte() {
    let mut copied = CopiedText::new(Path::new("t.dta"), "repeated long strings", 0);
    match copied.add(MIN_RESOLVED_TEXT_BYTES + 1) {
        Err(IqlebError::DecompressionBomb { expanded, .. }) => assert_eq!(
            expanded,
            format!(
                "more than 1.0 GiB of cell text copied from repeated long strings, {} times the size of this {} file",
                MIN_RESOLVED_TEXT_BYTES + 1,
                super::human_bytes(0)
            )
        ),
        other => panic!("{other:?}"),
    }
}

#[test]
fn copied_text_totals_and_ceilings_saturate_instead_of_wrapping() {
    let mut roomy = CopiedText::new(Path::new("t.dta"), "repeated long strings", u64::MAX);
    assert!(roomy.add(u64::MAX - 1).is_ok());
    let mut small = CopiedText::new(Path::new("t.dta"), "repeated long strings", 1);
    assert!(small.add(1).is_ok());
    assert!(small.add(u64::MAX).is_err());
}
