use super::staged::bof;
use super::staged_short::{changed, stage, workbook};
use crate::read::excel::xls::guard::book_tests::xls_book::record;

const BIFF5: u16 = 0x0500;
const BIFF8: u16 = 0x0600;

fn name(version: u16, length: usize, characters: u8, declared: u16, formula: &[u8]) -> Vec<u8> {
    let mut data = vec![0; length];
    data[3] = characters;
    data[4..6].copy_from_slice(&declared.to_le_bytes());
    if version == BIFF8 && length > 14 {
        data[14] = 0;
    }
    let at = length - formula.len();
    data[at..].copy_from_slice(formula);
    record(0x0018, &data)
}

fn plain(version: u16, length: usize, characters: u8, declared: u16) -> Vec<u8> {
    let formula = vec![0; usize::from(declared).min(length)];
    name(
        version,
        length,
        characters,
        declared.min(length as u16),
        &formula,
    )
}

fn rewritten(version: u16, name: Vec<u8>) -> bool {
    let (original, copy) = stage(&workbook(version, &name, &[])).unwrap();
    match copy {
        None => false,
        Some(copy) => {
            let at = original
                .windows(name.len())
                .position(|window| window == name)
                .unwrap();
            let changed = changed(&original, &copy);
            assert!(!changed.is_empty() && changed.iter().all(|i| (at..at + 2).contains(i)));
            assert_eq!(copy[at..at + 2], [0xFF, 0xFF]);
            true
        }
    }
}

#[test]
fn a_name_record_whose_formula_ends_at_the_record_is_not_rewritten() {
    for version in [BIFF5, BIFF8] {
        assert!(
            !rewritten(version, plain(version, 20, 1, 20)),
            "{version:#x}"
        );
    }
}

#[test]
fn a_name_record_whose_formula_is_one_byte_longer_than_the_record_is_rewritten() {
    for version in [BIFF5, BIFF8] {
        assert!(
            rewritten(version, name(version, 20, 1, 21, &[])),
            "{version:#x}"
        );
    }
}

#[test]
fn a_biff8_name_whose_text_fills_the_record_is_not_rewritten_and_one_byte_more_is() {
    assert!(!rewritten(BIFF8, plain(BIFF8, 15 + 9, 9, 0)));
    assert!(rewritten(BIFF8, plain(BIFF8, 14 + 9, 9, 0)));
}

#[test]
fn a_biff5_name_with_more_text_than_the_record_is_not_rewritten() {
    assert!(!rewritten(BIFF5, plain(BIFF5, 14 + 9, 200, 0)));
    assert!(!rewritten(BIFF5, plain(BIFF5, 14, 200, 0)));
}

fn defined(version: u16, ptg: u8, length: usize) -> Vec<u8> {
    let mut formula = vec![0; length];
    if let Some(first) = formula.first_mut() {
        *first = ptg;
    }
    name(version, fixed(version) + length, 0, length as u16, &formula)
}

fn fixed(version: u16) -> usize {
    if version == BIFF5 {
        14
    } else {
        15
    }
}

#[test]
fn an_error_reference_formula_with_every_operand_is_not_rewritten_and_one_byte_less_is() {
    for (ptgs, biff5, biff8) in [([0x3C, 0x5C, 0x7C], 13, 3), ([0x3D, 0x5D, 0x7D], 13, 3)] {
        for ptg in ptgs {
            for (version, needed) in [(BIFF5, biff5), (BIFF8, biff8)] {
                assert!(
                    !rewritten(version, defined(version, ptg, needed)),
                    "{ptg:#x} {version:#x}"
                );
                assert!(
                    rewritten(version, defined(version, ptg, needed - 1)),
                    "{ptg:#x} {version:#x}"
                );
            }
        }
    }
}

#[test]
fn a_reference_formula_with_every_operand_is_read_and_one_byte_less_is_refused() {
    for (ptgs, biff5, biff8) in [([0x3A, 0x5A, 0x7A], 18, 7), ([0x3B, 0x5B, 0x7B], 21, 11)] {
        for ptg in ptgs {
            for (version, needed) in [(BIFF5, biff5), (BIFF8, biff8)] {
                let whole = workbook(version, &defined(version, ptg, needed), &[]);
                assert!(stage(&whole).unwrap().1.is_none());
                let cut = workbook(version, &defined(version, ptg, needed - 1), &[]);
                let message = stage(&cut).unwrap_err();
                assert!(
                    message.contains("invalid-data: the NAME record with id 0x0018 at offset"),
                    "{message}"
                );
                assert!(message.contains("3-D reference"), "{message}");
                assert!(
                    message.contains(&format!("is {} bytes long", fixed(version) + needed - 1)),
                    "{message}"
                );
            }
        }
    }
}

#[test]
fn a_defined_name_formula_of_another_kind_is_not_rewritten() {
    for ptg in [0x00, 0x39, 0x3E, 0x44] {
        for version in [BIFF5, BIFF8] {
            assert!(!rewritten(version, defined(version, ptg, 1)), "{ptg:#x}");
        }
    }
}

#[test]
fn a_name_record_of_fourteen_bytes_is_read_and_one_of_thirteen_is_refused() {
    for version in [BIFF5, BIFF8] {
        let ok = plain(version, 14, 0, 0);
        assert!(stage(&workbook(version, &ok, &[])).is_ok());
        for length in [0, 3, 4, 5, 6, 13] {
            let short = record(0x0018, &vec![0; length]);
            let message = stage(&workbook(version, &short, &[])).unwrap_err();
            assert!(
                message.contains("invalid-data: the NAME record with id 0x0018 at offset"),
                "{message}"
            );
            assert!(
                message.contains(&format!("is {length} bytes long")),
                "{message}"
            );
            assert!(!message.contains("damaged"), "{message}");
        }
    }
}

#[test]
fn a_short_name_record_after_the_workbook_globals_is_left_alone() {
    let stream = workbook(BIFF8, &[], &[record(0x0018, &[0; 3])]);
    assert!(stage(&stream).unwrap().1.is_none());
}

#[test]
fn a_bound_sheet_of_four_bytes_is_refused_by_name() {
    let opening = bof(BIFF8, 5).len() + 8 + 4;
    let mut stream = bof(BIFF8, 5);
    stream.extend(record(0x0085, &(opening as u32).to_le_bytes()));
    stream.extend(record(0x000A, &[]));
    stream.extend(bof(BIFF8, 0x10));
    stream.extend(record(0x0006, &[0; 20]));
    stream.extend(record(0x000A, &[]));
    stream.resize(4096, 0);
    let message = stage(&stream).unwrap_err();
    assert!(
        message.contains("the BOUNDSHEET record with id 0x0085 at offset")
            && message.contains("is 4 bytes long"),
        "{message}"
    );
}
