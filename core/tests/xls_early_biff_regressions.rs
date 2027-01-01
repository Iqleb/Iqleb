use crate::common::parallel;
use crate::xls_alternate_record_ids::formula_at;
use crate::xls_early_biff_probe::{bof, boundsheet, label, pre_biff8, Family, BOF_IDS, VERSIONS};
use crate::xls_short_records::{assert_named_refusal, formula, number};
use crate::xls_sst_surrogate::{converted, record};
use crate::xls_stream_names::compound;

use iqleb_core::OutputFormat;

pub(crate) fn combos() -> Vec<Family> {
    let mut found = Vec::new();
    for bof in BOF_IDS {
        for version in VERSIONS {
            found.push(Family {
                bof,
                version,
                formula: None,
                name: None,
            });
        }
    }
    found
}

pub(crate) fn csv_of(family: Family, globals: &[u8], cells: &[Vec<u8>]) -> Result<String, String> {
    let (id, version) = (family.bof, family.version);
    let head = bof(id, version, 5).len() + globals.len() + boundsheet(family, 0).len() + 4;
    let mut stream = bof(id, version, 5);
    stream.extend(globals);
    stream.extend(boundsheet(family, head));
    stream.extend(record(0x000A, &[]));
    stream.extend(bof(id, version, 0x10));
    stream.extend(label(family, 0, "v"));
    for cell in cells {
        stream.extend(cell);
    }
    stream.extend(record(0x000A, &[]));
    converted(&compound(&[("Workbook", &stream)], 512), OutputFormat::Csv)
}

fn name_record(id: u16, pre8: bool, length: usize, characters: u8, declared: u16) -> Vec<u8> {
    let mut data = vec![0, 0, 0, characters];
    data.extend(declared.to_le_bytes());
    if !pre8 && length > 14 {
        data.resize(14, 0);
        data.push(0);
    }
    data.resize(length, b'n');
    record(id, &data)
}

pub(crate) fn describe(family: Family) -> String {
    format!("bof {:#06x} version {:#06x}", family.bof, family.version)
}

#[test]
fn a_short_formula_record_keeps_its_cached_number_in_an_early_workbook() {
    for family in combos() {
        for length in [16, 20, 21] {
            let cells = [
                formula(0x0006, 1, number(2.5), length),
                formula(0x0006, 2, number(-7.25), 22),
            ];
            assert_eq!(
                csv_of(family, &[], &cells).as_deref(),
                Ok("v\n2.5\n-7.25\n"),
                "{length} bytes, {}",
                describe(family)
            );
        }
    }
}

#[test]
fn a_formula_that_declares_tokens_past_its_record_keeps_its_cached_number() {
    for family in combos() {
        for declared in [1, 40, 4_000] {
            let cells = [formula_at(0x0006, 1, 0, 2.5, declared, &[0x1E, 1, 0])];
            assert_eq!(
                csv_of(family, &[], &cells).as_deref(),
                Ok("v\n2.5\n"),
                "{declared} declared, {}",
                describe(family)
            );
        }
    }
}

#[test]
fn a_formula_token_that_needs_more_operand_bytes_than_the_record_holds_keeps_its_cached_number() {
    for family in combos() {
        for rgce in [&[0x01u8, 0][..], &[0x25, 0, 0, 0], &[0x3A, 0, 0, 0, 0]] {
            let cells = [formula_at(0x0006, 1, 0, 2.5, rgce.len() as u16, rgce)];
            assert_eq!(
                csv_of(family, &[], &cells).as_deref(),
                Ok("v\n2.5\n"),
                "{rgce:02x?}, {}",
                describe(family)
            );
        }
    }
}

#[test]
fn a_name_record_that_calamine_cannot_parse_keeps_the_cached_values_in_an_early_workbook() {
    let shapes: [(&str, usize, u8, u16); 6] = [
        ("cch past the record", 15, 9, 0),
        ("cce past the record", 16, 1, 0xFFFF),
        ("cce at the record", 16, 1, 16),
        ("a one byte formula", 16, 1, 1),
        ("an error reference token with no operand", 16, 1, 2),
        ("no name text", 14, 0, 0),
    ];
    for family in combos() {
        let pre8 = pre_biff8(family.bof, family.version);
        for (shape, length, characters, declared) in shapes {
            let mut body = name_record(0x0018, pre8, length, characters, declared);
            if shape.starts_with("an error reference") {
                let at = body.len() - usize::from(declared);
                body[at] = 0x3C;
            }
            let cells = [formula(0x0006, 1, number(2.5), 22)];
            assert_eq!(
                csv_of(family, &body, &cells).as_deref(),
                Ok("v\n2.5\n"),
                "{shape}, {}",
                describe(family)
            );
        }
    }
}

#[test]
fn a_name_record_too_short_to_hold_its_fixed_fields_is_skipped_in_an_early_workbook() {
    for family in combos() {
        for length in [0, 3, 13] {
            let cells = [formula(0x0006, 1, number(2.5), 22)];
            assert_eq!(
                csv_of(family, &record(0x0018, &vec![0; length]), &cells).as_deref(),
                Ok("v\n2.5\n"),
                "{length} bytes, {}",
                describe(family)
            );
        }
    }
}

#[test]
fn a_name_record_with_a_cut_3d_reference_formula_is_skipped_in_an_early_workbook() {
    for family in combos() {
        let pre8 = pre_biff8(family.bof, family.version);
        let sizes = if pre8 { [18, 21] } else { [7, 11] };
        for (ptg, whole) in [0x3A, 0x3B].into_iter().zip(sizes) {
            let mut data = name_record(0x0018, pre8, 15 + whole - 1, 0, (whole - 1) as u16);
            let at = data.len() - (whole - 1);
            data[at] = ptg;
            let cells = [formula(0x0006, 1, number(2.5), 22)];
            assert_eq!(
                csv_of(family, &data, &cells).as_deref(),
                Ok("v\n2.5\n"),
                "{ptg:#x}, {}",
                describe(family)
            );
        }
    }
}

#[test]
fn a_formula_record_too_short_to_hold_a_cell_is_refused_by_name_in_an_early_workbook() {
    for family in combos() {
        for length in [0, 4, 14, 15] {
            let message =
                csv_of(family, &[], &[formula(0x0006, 1, number(2.5), length)]).unwrap_err();
            assert_named_refusal(&message, "FORMULA", "0x0006", length);
        }
    }
}

#[test]
fn the_alternate_name_id_of_an_early_workbook_is_ignored_whatever_its_length() {
    let combos = combos();
    let read = parallel::in_processes(
        "xls_early_biff_regressions::the_alternate_name_id_of_an_early_workbook_is_ignored_whatever_its_length",
        0..combos.len() * 40,
        |picked| {
            picked
                .map(|at| {
                    let (family, length) = (combos[at / 40], at % 40);
                    let pre8 = pre_biff8(family.bof, family.version);
                    let body = name_record(0x0218, pre8, length, 3, 0xFFFF);
                    assert_eq!(
                        csv_of(family, &body, &[]).as_deref(),
                        Ok("v\n"),
                        "NAME 0x0218 of {length} bytes, {}",
                        describe(family)
                    );
                })
                .count()
        },
    );
    assert!(read.is_none_or(|read| read == combos.len() * 40));
}
