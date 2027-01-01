use crate::xls_alternate_record_ids::formula_at;
use crate::xls_short_records::{csv_of, BIFF5, BIFF8};
use crate::xls_sst_surrogate::record;

fn csv(version: u16, rows: &[(f64, Vec<u8>)]) -> Result<String, String> {
    let cells: Vec<Vec<u8>> = (1u16..)
        .zip(rows)
        .map(|(row, (cached, rgce))| formula_at(0x0006, row, 0, *cached, rgce.len() as u16, rgce))
        .collect();
    csv_of(version, &[], &cells)
}

fn expected(rows: &[(f64, Vec<u8>)]) -> String {
    let mut text = "v\n".to_string();
    for (cached, _) in rows {
        text.push_str(&format!("{cached}\n"));
    }
    text
}

fn truncated_operands() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("PtgExp", vec![0x01, 0, 0]),
        ("PtgRef", vec![0x44, 0, 0]),
        ("PtgArea", vec![0x25, 0, 0, 0, 0, 0]),
        ("PtgName", vec![0x43, 1, 0, 0]),
        ("PtgFunc", vec![0x21]),
        ("PtgFuncVar", vec![0x42, 1, 0]),
        ("PtgInt", vec![0x1E, 5]),
        ("PtgNum", vec![0x1F, 0, 0, 0, 0]),
        ("PtgStr", vec![0x17, 9, 0, b'a']),
        ("PtgAttr", vec![0x19, 0x01, 0]),
        ("PtgArray", vec![0x20, 0, 0, 0]),
        ("PtgRef3d", vec![0x3A, 0, 0, 0, 0]),
        ("PtgArea3d", vec![0x3B, 0, 0, 0, 0, 0, 0]),
    ]
}

fn corpus_shape() -> Vec<u8> {
    let mut rgce = vec![0x19, 0x01, 0, 0, 0x17, 8];
    rgce.extend(b"filename");
    rgce.extend([0x42, 0x01, 0x7D, 0x00]);
    rgce
}

#[test]
fn a_biff5_string_literal_that_calamine_over_skips_converts_as_its_cached_value() {
    let rows = [(1.5, vec![0x1E, 7, 0]), (41.75, corpus_shape())];
    assert_eq!(csv(BIFF5, &rows).unwrap(), expected(&rows));
}

#[test]
fn a_truncated_token_operand_keeps_the_cached_value_in_biff5_and_biff8() {
    for version in [BIFF5, BIFF8] {
        for (token, rgce) in truncated_operands() {
            let rows = [
                (1.5, vec![0x1E, 7, 0]),
                (2.5, rgce),
                (3.5, vec![0x1E, 9, 0]),
            ];
            assert_eq!(
                csv(version, &rows).as_deref(),
                Ok(expected(&rows).as_str()),
                "{token} in {version:#x}"
            );
        }
    }
}

#[test]
fn a_formula_without_a_truncated_token_keeps_every_cached_value() {
    for version in [BIFF5, BIFF8] {
        let mut reference = vec![0x44, 0, 0, 0];
        if version == BIFF8 {
            reference.push(0);
        }
        reference.extend([0x1E, 1, 0, 0x03]);
        let rows = [
            (1.0, vec![0x1E, 7, 0]),
            (2.0, reference),
            (3.0, vec![0x01, 1, 0, 2, 0]),
        ];
        assert_eq!(csv(version, &rows).unwrap(), expected(&rows));
    }
}

#[test]
fn a_declared_token_count_past_the_record_keeps_the_cached_value_in_biff5_and_biff8() {
    for version in [BIFF5, BIFF8] {
        for (declared, rgce) in [
            (3, vec![]),
            (4, vec![0x1E, 7, 0]),
            (0xFFFF, vec![0x1E, 7, 0]),
            (200, vec![0x44, 0, 0, 0, 0, 0x03]),
        ] {
            assert_eq!(
                csv_of(
                    version,
                    &[],
                    &[formula_at(0x0006, 1, 0, 2.5, declared, &rgce)]
                )
                .as_deref(),
                Ok("v\n2.5\n"),
                "{declared} in {version:#x}"
            );
        }
    }
}

fn name_record(version: u16, declared: u16) -> Vec<u8> {
    let mut data = vec![0, 0, 0, 1];
    data.extend(declared.to_le_bytes());
    data.extend([0; 8]);
    if version == BIFF8 {
        data.push(0);
    }
    data.extend(b"n");
    record(0x0018, &data)
}

#[test]
fn a_name_record_declaring_more_formula_bytes_than_it_holds_keeps_the_cached_values() {
    for version in [BIFF5, BIFF8] {
        for declared in [0, 3, 16, 0xFFFF] {
            let name = name_record(version, declared);
            let cell = formula_at(0x0006, 1, 0, 2.5, 3, &[0x1E, 7, 0]);
            assert_eq!(
                csv_of(version, &name, &[cell]).as_deref(),
                Ok("v\n2.5\n"),
                "{declared} in {version:#x}"
            );
        }
    }
}
