use std::path::Path;

use super::inflated::refuse_if_inflated;
use crate::IqlebError;

fn parts(sizes: &[u64]) -> Vec<(String, u64)> {
    sizes
        .iter()
        .enumerate()
        .map(|(index, size)| (format!("xl/worksheets/sheet{index}.xml"), *size))
        .collect()
}

#[test]
fn parts_totalling_the_ceiling_pass_and_one_byte_more_is_refused() {
    let book = Path::new("book.xlsx");
    assert!(refuse_if_inflated(book, &parts(&[400, 300, 300]), 1000).is_ok());
    let error = refuse_if_inflated(book, &parts(&[400, 300, 301]), 1000).unwrap_err();
    assert_eq!(error.kind(), "decompression-bomb");
}

#[test]
fn each_part_under_the_ceiling_is_refused_together_and_names_the_largest() {
    let error =
        refuse_if_inflated(Path::new("book.xlsx"), &parts(&[600, 900, 700]), 1000).unwrap_err();
    match error {
        IqlebError::DecompressionBomb {
            path,
            expanded,
            limit,
        } => {
            assert_eq!(path, "book.xlsx");
            assert!(
                expanded.contains("'xl/worksheets/sheet1.xml'"),
                "{expanded}"
            );
            assert!(expanded.contains("2.1 KiB of XML parts"), "{expanded}");
            assert!(
                expanded.contains("'xl/worksheets/sheet1.xml', 900 B)"),
                "{expanded}"
            );
            assert_eq!(limit, "1000 B");
        }
        other => panic!("{other}"),
    }
}

#[test]
fn no_parts_and_overflowing_sizes_are_handled() {
    let book = Path::new("book.xlsx");
    assert!(refuse_if_inflated(book, &[], 0).is_ok());
    let error = refuse_if_inflated(book, &parts(&[u64::MAX, u64::MAX]), u64::MAX - 1);
    assert!(error.is_err());
}
