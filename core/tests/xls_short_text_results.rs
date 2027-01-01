use crate::xls_short_records::{
    assert_named_refusal, csv_of, failure, formula, number, string_record, BIFF5, BIFF8,
    TEXT_RESULT,
};
use crate::xls_sst_surrogate::record;

const ARRAY: u16 = 0x0221;
const ARRAY_BIFF3: u16 = 0x0021;
const SHARED: u16 = 0x04BC;
const TABLEOP: u16 = 0x0236;
const TABLEOP_BIFF3: u16 = 0x0037;
const TABLEOP_BIFF2: u16 = 0x0036;
const TABLE: u16 = 0x0237;

fn between(kind: u16) -> Vec<u8> {
    record(kind, &[0; 16])
}

#[test]
fn one_record_xlrd_skips_between_a_short_text_formula_and_its_string_keeps_the_text() {
    for version in [BIFF5, BIFF8] {
        for length in [16, 20, 21] {
            for kind in [
                ARRAY,
                ARRAY_BIFF3,
                SHARED,
                TABLEOP,
                TABLEOP_BIFF3,
                TABLEOP_BIFF2,
            ] {
                let cells = [
                    formula(0x0006, 1, TEXT_RESULT, length),
                    between(kind),
                    string_record(version, "hello"),
                    formula(0x0006, 2, number(4.0), 22),
                ];
                assert_eq!(
                    csv_of(version, &[], &cells).as_deref(),
                    Ok("v\nhello\n4\n"),
                    "{kind:#06x} after {length} bytes in {version:#x}"
                );
            }
        }
    }
}

#[test]
fn two_records_or_one_xlrd_rejects_between_a_short_text_formula_and_its_string_stay_refused() {
    let pairs: [&[u16]; 6] = [
        &[ARRAY, ARRAY],
        &[SHARED, ARRAY],
        &[TABLEOP, TABLEOP],
        &[ARRAY, TABLEOP],
        &[TABLE],
        &[0x0006],
    ];
    for version in [BIFF5, BIFF8] {
        for kinds in pairs {
            let mut cells = vec![formula(0x0006, 1, TEXT_RESULT, 20)];
            cells.extend(kinds.iter().map(|kind| match *kind {
                0x0006 => formula(0x0006, 2, number(1.0), 22),
                kind => between(kind),
            }));
            cells.push(string_record(version, "hello"));
            let message = failure(version, &[], &cells);
            assert_named_refusal(&message, "FORMULA", "0x0006", 20);
            assert!(message.contains("STRING"), "{message}");
        }
    }
}

#[test]
fn a_number_record_after_a_short_text_formula_stays_refused() {
    for version in [BIFF5, BIFF8] {
        let cells = [
            formula(0x0006, 1, TEXT_RESULT, 20),
            record(0x0203, &[2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
            string_record(version, "hello"),
        ];
        let message = failure(version, &[], &cells);
        assert_named_refusal(&message, "FORMULA", "0x0006", 20);
    }
}
