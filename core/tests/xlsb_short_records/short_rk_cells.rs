use super::support::*;
use std::path::{Path, PathBuf};

fn write_short_serials(
    dir: &Path,
    name: &str,
    cells: &[(u32, u32)],
    as_rk: bool,
    date_1904: bool,
) -> PathBuf {
    let mut sheet_data = vec![
        row(0),
        record(CELL_ST, &full(0, 0, &wide("id"))),
        record(SHORT_ST, &short(0, &wide("v"))),
    ];
    for (index, (style, value)) in cells.iter().enumerate() {
        let id = index as u32 + 1;
        sheet_data.push(row(id));
        sheet_data.push(record(CELL_RK, &full(0, 0, &rk_integer(id))));
        sheet_data.push(if as_rk {
            record(SHORT_RK, &short(*style, &rk_integer(*value)))
        } else {
            record(SHORT_REAL, &short(*style, &f64::from(*value).to_le_bytes()))
        });
    }
    let mut parts = workbook_parts(&sheet_data);
    if date_1904 {
        parts[1].1[3] = 1;
    }
    write_parts(dir, name, parts)
}

fn short_rk_and_real_csv(cells: &[(u32, u32)], date_1904: bool) -> (String, String) {
    let dir = tempfile::tempdir().unwrap();
    let rk = to_csv(&write_short_serials(
        dir.path(),
        "rk.xlsb",
        cells,
        true,
        date_1904,
    ));
    let real = to_csv(&write_short_serials(
        dir.path(),
        "real.xlsb",
        cells,
        false,
        date_1904,
    ));
    (rk, real)
}

#[test]
fn whole_number_date_cells_stored_as_short_rk_read_as_dates() {
    let (rk, real) = short_rk_and_real_csv(&[(DATE_STYLE, 61), (DATE_STYLE, 366)], false);
    assert_eq!(rk, "id,v\n1,1900-03-01\n2,1900-12-31\n");
    assert_eq!(rk, real);
}

#[test]
fn whole_number_duration_cells_stored_as_short_rk_read_as_durations() {
    let (rk, real) = short_rk_and_real_csv(&[(DURATION_STYLE, 2), (DURATION_STYLE, 3)], false);
    assert_eq!(rk, "id,v\n1,48:00:00\n2,72:00:00\n");
    assert_eq!(rk, real);
}

#[test]
fn short_rk_date_cells_honour_the_1904_date_system() {
    let (rk, real) = short_rk_and_real_csv(&[(DATE_STYLE, 1), (DATE_STYLE, 366)], true);
    assert_eq!(rk, "id,v\n1,1904-01-02\n2,1905-01-01\n");
    assert_eq!(rk, real);
}

#[test]
fn whole_number_short_rk_cells_without_a_date_style_stay_integers() {
    let (rk, real) = short_rk_and_real_csv(&[(0, 61), (0, 7)], false);
    assert_eq!(rk, "id,v\n1,61\n2,7\n");
    assert_eq!(rk, real);
}

#[test]
fn short_rk_cells_with_the_divide_flag_or_a_float_keep_their_values() {
    let dir = tempfile::tempdir().unwrap();
    let cells = vec![
        row(0),
        record(CELL_ST, &full(0, 0, &wide("id"))),
        record(SHORT_ST, &short(0, &wide("v"))),
        row(1),
        record(CELL_RK, &full(0, 0, &rk_integer(1))),
        record(
            SHORT_RK,
            &short(DATE_STYLE, &((4_530_600u32 << 2) | 3).to_le_bytes()),
        ),
        row(2),
        record(CELL_RK, &full(0, 0, &rk_integer(2))),
        record(SHORT_RK, &short(0, &((250u32 << 2) | 3).to_le_bytes())),
        row(3),
        record(CELL_RK, &full(0, 0, &rk_integer(3))),
        record(SHORT_RK, &short(0, &0x3FE0_0000u32.to_le_bytes())),
    ];
    let csv = to_csv(&write_xlsb(dir.path(), "short_divided.xlsb", &cells));
    assert_eq!(csv, "id,v\n1,2024-01-15\n2,2.5\n3,0.5\n");
}

#[test]
fn a_truncated_or_undersized_short_rk_record_is_refused_not_rewritten() {
    let dir = tempfile::tempdir().unwrap();
    let mut cells = header_row();
    cells.push(row(1));
    cells.push(vec![SHORT_RK as u8, 8, 0, 0, 0, 0]);
    let input = write_xlsb(dir.path(), "truncated_rk.xlsb", &cells);
    assert!(conversion_error(&input).contains("the Excel reader could not decode this file"));

    let mut cells = header_row();
    cells.push(row(1));
    cells.push(record(SHORT_RK, &[0, 0, 0, 0]));
    let input = write_xlsb(dir.path(), "undersized_rk.xlsb", &cells);
    assert!(conversion_error(&input).contains("the Excel reader could not decode this file"));
}
