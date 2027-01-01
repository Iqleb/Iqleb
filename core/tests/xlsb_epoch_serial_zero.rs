use crate::xlsb_short_records::{
    full, record, row, short, to_csv, wide, workbook_parts, write_parts,
};

use std::path::{Path, PathBuf};

const CELL_RK: u16 = 0x02;
const CELL_REAL: u16 = 0x05;
const CELL_ST: u16 = 0x06;
const SHORT_RK: u16 = 0x0D;
const SHORT_ST: u16 = 0x11;
const SHORT_REAL: u16 = 0x10;
const DATE_STYLE: u32 = 1;
const DURATION_STYLE: u32 = 2;
const DATE_TIME_STYLE: u32 = 3;
const TIME_STYLE: u32 = 4;

#[derive(Clone, Copy)]
enum Layout {
    FullRk,
    FullReal,
    ShortRk,
    ShortReal,
}

fn styles() -> Vec<u8> {
    let mut styles = record(0x269, &5u32.to_le_bytes());
    for format in [0u16, 14, 46, 22, 21] {
        let mut xf = 0u16.to_le_bytes().to_vec();
        xf.extend(format.to_le_bytes());
        xf.extend([0u8; 8]);
        styles.extend(record(0x2F, &xf));
    }
    styles
}

fn rk(value: u32) -> [u8; 4] {
    ((value << 2) | 2).to_le_bytes()
}

fn book(dir: &Path, layout: Layout, cells: &[(u32, u32)], date_1904: bool) -> PathBuf {
    let mut data = vec![row(0), record(CELL_ST, &full(0, 0, &wide("v")))];
    for (index, (style, value)) in cells.iter().enumerate() {
        data.push(row(index as u32 + 1));
        data.push(match layout {
            Layout::FullRk => record(CELL_RK, &full(0, *style, &rk(*value))),
            Layout::FullReal => record(
                CELL_REAL,
                &full(0, *style, &f64::from(*value).to_le_bytes()),
            ),
            Layout::ShortRk => record(SHORT_RK, &short(*style, &rk(*value))),
            Layout::ShortReal => {
                record(SHORT_REAL, &short(*style, &f64::from(*value).to_le_bytes()))
            }
        });
    }
    let mut parts = workbook_parts(&data);
    parts[2].1 = styles();
    if date_1904 {
        parts[1].1[3] = 1;
    }
    write_parts(dir, "epoch.xlsb", parts)
}

fn csv_of(layout: Layout, cells: &[(u32, u32)], date_1904: bool) -> String {
    let dir = tempfile::tempdir().unwrap();
    to_csv(&book(dir.path(), layout, cells, date_1904))
}

const LAYOUTS: [Layout; 4] = [
    Layout::FullRk,
    Layout::FullReal,
    Layout::ShortRk,
    Layout::ShortReal,
];

#[test]
fn a_1904_date_only_cell_with_serial_zero_reads_as_the_epoch_day() {
    for layout in LAYOUTS {
        let csv = csv_of(
            layout,
            &[(DATE_STYLE, 0), (DATE_STYLE, 1), (DATE_STYLE, 0)],
            true,
        );
        assert_eq!(csv, "v\n1904-01-01\n1904-01-02\n1904-01-01\n");
    }
}

#[test]
fn the_1900_system_and_other_serials_read_as_before() {
    for layout in LAYOUTS {
        assert_eq!(
            csv_of(
                layout,
                &[(DATE_STYLE, 1), (DATE_STYLE, 61), (DATE_STYLE, 1461)],
                false
            ),
            "v\n1900-01-01\n1900-03-01\n1903-12-31\n"
        );
        assert_eq!(
            csv_of(
                layout,
                &[(DATE_STYLE, 59), (DATE_STYLE, 60), (DATE_STYLE, 61)],
                true
            ),
            "v\n1904-02-29\n1904-03-01\n1904-03-02\n"
        );
    }
}

#[test]
fn zero_in_a_duration_format_reads_as_a_duration_in_either_system() {
    for layout in LAYOUTS {
        for date_1904 in [false, true] {
            assert_eq!(
                csv_of(
                    layout,
                    &[(DURATION_STYLE, 0), (DURATION_STYLE, 2)],
                    date_1904
                ),
                "v\n00:00:00\n48:00:00\n"
            );
        }
    }
}

#[test]
fn serial_zero_in_the_1900_system_reads_as_before() {
    for layout in LAYOUTS {
        assert_eq!(
            csv_of(layout, &[(DATE_STYLE, 0), (DATE_STYLE, 1)], false),
            "v\n1899-12-31\n1900-01-01\n"
        );
    }
}

#[test]
fn a_general_cell_holding_zero_stays_a_number_in_the_1904_system() {
    for layout in LAYOUTS {
        assert_eq!(csv_of(layout, &[(0, 0), (0, 1)], true), "v\n0\n1\n");
    }
}

fn negative_zero_csv(style: u32, date_1904: bool) -> String {
    let dir = tempfile::tempdir().unwrap();
    let data = vec![
        row(0),
        record(CELL_ST, &full(0, 0, &wide("v"))),
        record(SHORT_ST, &short(0, &wide("w"))),
        row(1),
        record(CELL_REAL, &full(0, style, &(-0.0f64).to_le_bytes())),
        record(SHORT_REAL, &short(0, &5.0f64.to_le_bytes())),
    ];
    let mut parts = workbook_parts(&data);
    if date_1904 {
        parts[1].1[3] = 1;
    }
    to_csv(&write_parts(dir.path(), "negative.xlsb", parts))
}

#[test]
fn a_stored_negative_zero_is_not_taken_for_the_epoch_day() {
    assert_eq!(negative_zero_csv(DATE_STYLE, false), "v,w\n1899-12-31,5\n");
    assert_eq!(negative_zero_csv(DURATION_STYLE, true), "v,w\n00:00:00,5\n");
    assert_eq!(
        negative_zero_csv(DURATION_STYLE, false),
        "v,w\n00:00:00,5\n"
    );
}

#[test]
fn zero_in_a_date_time_format_stays_a_time_of_day_in_either_system() {
    for layout in LAYOUTS {
        assert_eq!(
            csv_of(layout, &[(DATE_TIME_STYLE, 0), (DATE_TIME_STYLE, 1)], false),
            "v\n1899-12-31\n1900-01-01\n"
        );
        assert_eq!(
            csv_of(layout, &[(DATE_TIME_STYLE, 0), (DATE_TIME_STYLE, 1)], true),
            "v\n1899-12-31\n1904-01-02\n"
        );
    }
}

fn mixed_csv(cells: &[(u32, f64)]) -> String {
    let dir = tempfile::tempdir().unwrap();
    let mut data = vec![row(5), record(CELL_ST, &full(3, 0, &wide("v")))];
    for (index, (style, value)) in cells.iter().enumerate() {
        data.push(row(index as u32 + 6));
        data.push(record(CELL_REAL, &full(3, *style, &value.to_le_bytes())));
    }
    let mut parts = workbook_parts(&data);
    parts[2].1 = styles();
    parts[1].1[3] = 1;
    to_csv(&write_parts(dir.path(), "mixed.xlsb", parts))
}

#[test]
fn only_a_date_only_zero_becomes_the_epoch_day_next_to_stored_negative_zeros() {
    let cells = [
        (DATE_STYLE, 0.0),
        (TIME_STYLE, -0.0),
        (DATE_TIME_STYLE, -0.0),
        (DATE_STYLE, -0.0),
        (TIME_STYLE, 0.0),
    ];
    assert_eq!(
        mixed_csv(&cells),
        "v\n1904-01-01\n1899-12-31\n1899-12-31\n1899-12-31\n1899-12-31\n"
    );
}

#[test]
fn a_date_only_zero_far_from_the_origin_becomes_the_epoch_day_in_its_own_cell() {
    let cells = [(DATE_STYLE, 1.0), (DATE_STYLE, 0.0), (DATE_STYLE, 2.0)];
    assert_eq!(mixed_csv(&cells), "v\n1904-01-02\n1904-01-01\n1904-01-03\n");
}

#[test]
fn a_stored_value_equal_to_the_smallest_subnormal_is_left_alone_without_a_date_only_zero() {
    let cells = [(DATE_STYLE, f64::from_bits(1))];
    assert_eq!(mixed_csv(&cells), "v\n1899-12-31\n");
}

fn flagged_csv(flags: u8) -> String {
    let dir = tempfile::tempdir().unwrap();
    let data = vec![
        row(0),
        record(CELL_ST, &full(0, 0, &wide("v"))),
        row(1),
        record(CELL_REAL, &full(0, DATE_STYLE, &0f64.to_le_bytes())),
    ];
    let mut parts = workbook_parts(&data);
    parts[2].1 = styles();
    parts[1].1[3] = flags;
    to_csv(&write_parts(dir.path(), "flags.xlsb", parts))
}

#[test]
fn only_the_first_workbook_property_bit_selects_the_1904_system() {
    assert_eq!(flagged_csv(1), "v\n1904-01-01\n");
    assert_eq!(flagged_csv(3), "v\n1904-01-01\n");
    assert_eq!(flagged_csv(2), "v\n1899-12-31\n");
    assert_eq!(flagged_csv(0), "v\n1899-12-31\n");
}
