use super::charge_tests::{package, record, wide};
use super::*;

const GENERAL: u32 = 0;
const DATE: u32 = 1;
const SECOND_CUSTOM: u32 = 2;

fn xf(format: u16) -> Vec<u8> {
    let mut body = 0u16.to_le_bytes().to_vec();
    body.extend(format.to_le_bytes());
    body.extend([0u8; 8]);
    record(0x2F, &body)
}

fn fmt(id: u16, code: &str) -> Vec<u8> {
    let mut body = id.to_le_bytes().to_vec();
    body.extend(wide(code));
    record(0x2C, &body)
}

fn styles(custom: &[(u16, &str)], formats: &[u16]) -> Vec<u8> {
    let mut out = record(0x267, &(custom.len() as u32).to_le_bytes());
    for (id, code) in custom {
        out.extend(fmt(*id, code));
    }
    out.extend(record(0x268, &[]));
    out.extend(record(0x269, &(formats.len() as u32).to_le_bytes()));
    for format in formats {
        out.extend(xf(*format));
    }
    out.extend(record(0x26A, &[]));
    out
}

fn rk(value: u32) -> [u8; 4] {
    ((value << 2) | 2).to_le_bytes()
}

fn full_rk(style: u32) -> Vec<u8> {
    let mut body = 0u32.to_le_bytes().to_vec();
    body.extend(style.to_le_bytes());
    body.extend(rk(7));
    record(CELL_RK, &body)
}

fn sheet(cell: &[u8]) -> Vec<u8> {
    [
        record(0x81, &[]),
        record(ROW_HEADER, &0u32.to_le_bytes()),
        cell.to_vec(),
        record(END_SHEET_DATA, &[]),
    ]
    .concat()
}

fn copied(parts: &[(&str, Vec<u8>)]) -> Option<bool> {
    let dir = tempfile::tempdir().unwrap();
    let staged = normalize_io(&package(dir.path(), parts), u64::MAX).ok()?;
    Some(staged.0.is_some())
}

fn needs_copy(styles: Vec<u8>, cell: &[u8]) -> bool {
    let sheet = ("xl/worksheets/sheet1.bin", sheet(cell));
    copied(&[("xl/styles.bin", styles), sheet]).unwrap()
}

#[test]
fn whole_number_rk_cells_with_a_general_style_are_opened_in_place() {
    assert!(!needs_copy(styles(&[], &[0, 14, 46]), &full_rk(GENERAL)));
}

#[test]
fn whole_number_rk_cells_with_a_date_style_get_a_copy() {
    assert!(needs_copy(styles(&[], &[0, 14, 46]), &full_rk(DATE)));
}

#[test]
fn time_only_and_duration_styles_get_a_copy() {
    assert!(needs_copy(styles(&[], &[0, 18]), &full_rk(DATE)));
    assert!(needs_copy(styles(&[], &[0, 46]), &full_rk(DATE)));
}

#[test]
fn a_custom_date_format_gets_a_copy_and_a_custom_number_format_does_not() {
    let table = styles(&[(164, "yyyy-mm-dd"), (165, "0.00")], &[0, 164, 165]);
    assert!(needs_copy(table.clone(), &full_rk(DATE)));
    assert!(!needs_copy(table, &full_rk(SECOND_CUSTOM)));
}

#[test]
fn a_custom_duration_format_gets_a_copy() {
    let table = styles(&[(165, "[h]:mm:ss")], &[0, 165]);
    assert!(needs_copy(table, &full_rk(DATE)));
}

#[test]
fn a_style_index_past_the_cell_formats_is_not_a_date_style() {
    assert!(!needs_copy(styles(&[], &[0, 14]), &full_rk(9)));
}

#[test]
fn a_date_format_among_the_cell_style_formats_does_not_shift_the_cell_formats() {
    let mut table = record(0x272, &1u32.to_le_bytes());
    table.extend(xf(14));
    table.extend(record(0x273, &[]));
    table.extend(styles(&[], &[0]));
    assert!(!needs_copy(table, &full_rk(0)));
}

#[test]
fn a_styles_part_stored_after_the_sheet_still_applies() {
    let sheet = ("xl/worksheets/sheet1.bin", sheet(&full_rk(DATE)));
    let styles = ("xl/styles.bin", styles(&[], &[0, 14]));
    assert_eq!(copied(&[sheet, styles]), Some(true));
}

#[test]
fn a_workbook_without_a_styles_part_is_opened_in_place() {
    let sheet = ("xl/worksheets/sheet1.bin", sheet(&full_rk(DATE)));
    assert_eq!(copied(&[sheet]), Some(false));
}

#[test]
fn a_truncated_styles_part_is_a_read_failure() {
    let mut table = styles(&[], &[0, 14]);
    table.truncate(table.len() - 20);
    let sheet = ("xl/worksheets/sheet1.bin", sheet(&full_rk(GENERAL)));
    assert_eq!(copied(&[("xl/styles.bin", table), sheet]), None);
}

#[test]
fn the_flag_bits_above_the_style_index_do_not_hide_a_date_style() {
    assert!(needs_copy(
        styles(&[], &[0, 14]),
        &full_rk(DATE | 0x0100_0000)
    ));
}
