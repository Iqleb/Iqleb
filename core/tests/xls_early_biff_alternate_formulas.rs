use crate::common::csv_text::csv_text;
use crate::common::parallel;
use crate::xls_alternate_record_ids::formula_at;
use crate::xls_early_biff_probe::{families, probe_book, Family};
use crate::xls_early_biff_regressions::{combos, csv_of, describe};
use crate::xls_short_records::{assert_named_refusal, formula, number};
use crate::xls_sst_surrogate::record;
use crate::xls_stream_names::compound;

fn early() -> Vec<Family> {
    combos()
        .into_iter()
        .filter(|family| !(family.bof == 0x0809 && matches!(family.version, 0x0003 | 0x0004)))
        .collect()
}

const ALTERNATE_IDS: [u16; 2] = [0x0206, 0x0406];

fn dimensions(length: usize) -> Vec<u8> {
    let mut body = vec![0; length];
    body.iter_mut()
        .skip(2)
        .step_by(4)
        .for_each(|byte| *byte = 1);
    record(0x0200, &body)
}

#[test]
fn an_alternate_id_formula_keeps_its_cached_number_in_an_early_workbook() {
    for family in early() {
        for kind in ALTERNATE_IDS {
            for length in [16, 20, 21, 22, 30] {
                let cells = [formula(kind, 1, number(2.5), length)];
                assert_eq!(
                    csv_of(family, &[], &cells).as_deref(),
                    Ok("v\n2.5\n"),
                    "{kind:#06x} of {length} bytes, {}",
                    describe(family)
                );
            }
        }
    }
}

#[test]
fn an_alternate_id_formula_with_unreadable_tokens_keeps_its_cached_number_in_an_early_workbook() {
    for family in early() {
        for kind in ALTERNATE_IDS {
            for (declared, rgce) in [
                (40, &[0x1Eu8, 1, 0][..]),
                (2, &[0x01, 0]),
                (5, &[0x3A, 0, 0, 0, 0]),
            ] {
                assert_eq!(
                    csv_of(family, &[], &[formula_at(kind, 1, 0, 2.5, declared, rgce)]).as_deref(),
                    Ok("v\n2.5\n"),
                    "{kind:#06x} declaring {declared}, {}",
                    describe(family)
                );
            }
        }
    }
}

#[test]
fn an_alternate_id_formula_too_short_to_hold_a_cell_is_refused_by_name_in_an_early_workbook() {
    for family in early() {
        for kind in ALTERNATE_IDS {
            for length in [0, 4, 14, 15] {
                let message =
                    csv_of(family, &[], &[formula(kind, 1, number(2.5), length)]).unwrap_err();
                assert_named_refusal(&message, "FORMULA", &format!("{kind:#06x}"), length);
            }
        }
    }
}

#[test]
fn an_early_workbook_sheet_extent_of_any_length_is_left_alone() {
    for family in early() {
        for length in [0, 2, 6, 8, 9, 10, 12, 14, 16] {
            let globals = [];
            let plain = csv_of(
                family,
                &globals,
                &[dimensions(length), formula(0x0006, 1, number(2.5), 22)],
            )
            .map_err(|_| ());
            let alternate = csv_of(
                family,
                &globals,
                &[dimensions(length), formula(0x0206, 1, number(2.5), 22)],
            )
            .map_err(|_| ());
            assert_eq!(
                alternate,
                plain,
                "DIMENSIONS of {length} bytes, {}",
                describe(family)
            );
        }
    }
}

fn probed(seed: u64, family: Family) -> Result<String, String> {
    let dir = tempfile::tempdir().unwrap();
    let book = dir.path().join("book.xls");
    std::fs::write(
        &book,
        compound(&[("Workbook", &probe_book(seed, family))], 512),
    )
    .unwrap();
    csv_text(&book).map_err(|error| {
        error
            .to_string()
            .replace(dir.path().to_str().unwrap(), "<dir>")
            .replace("0x0206", "0x0006")
            .replace("0x0406", "0x0006")
    })
}

#[test]
fn every_probed_early_workbook_reads_an_alternate_formula_id_as_the_plain_id() {
    let kept = early();
    let families = families();
    let compared = parallel::in_processes(
        "xls_early_biff_alternate_formulas::every_probed_early_workbook_reads_an_alternate_formula_id_as_the_plain_id",
        0..families.len(),
        |picked| {
            picked
                .map(|at| {
                    let family = families[at];
                    let Some(id @ (0x0206 | 0x0406)) = family.formula else {
                        return;
                    };
                    if !kept
                        .iter()
                        .any(|k| k.bof == family.bof && k.version == family.version)
                    {
                        return;
                    }
                    let plain = Family {
                        formula: Some(0x0006),
                        ..family
                    };
                    for seed in 1..=25 {
                        assert_eq!(
                            probed(seed, family),
                            probed(seed, plain),
                            "{id:#06x} seed {seed}, {}",
                            describe(family)
                        );
                    }
                })
                .count()
        },
    );
    assert!(compared.is_none_or(|compared| compared == families.len()));
}
