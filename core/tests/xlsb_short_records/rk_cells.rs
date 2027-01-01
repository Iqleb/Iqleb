use super::support::*;
use std::path::{Path, PathBuf};

fn write_serials(
    dir: &Path,
    name: &str,
    cells: &[(u32, f64)],
    as_rk: bool,
    date_1904: bool,
) -> PathBuf {
    let mut sheet_data = vec![row(0), record(CELL_ST, &full(0, 0, &wide("v")))];
    for (index, (style, value)) in cells.iter().enumerate() {
        sheet_data.push(row(index as u32 + 1));
        sheet_data.push(if as_rk {
            let body = (((*value as i32) << 2) | 2).to_le_bytes();
            record(CELL_RK, &full(0, *style, &body))
        } else {
            record(CELL_REAL, &full(0, *style, &value.to_le_bytes()))
        });
    }
    let mut parts = workbook_parts(&sheet_data);
    if date_1904 {
        parts[1].1[3] = 1;
    }
    write_parts(dir, name, parts)
}

fn rk_and_real_csv(cells: &[(u32, f64)], date_1904: bool) -> (String, String) {
    let dir = tempfile::tempdir().unwrap();
    let rk = to_csv(&write_serials(
        dir.path(),
        "rk.xlsb",
        cells,
        true,
        date_1904,
    ));
    let real = to_csv(&write_serials(
        dir.path(),
        "real.xlsb",
        cells,
        false,
        date_1904,
    ));
    (rk, real)
}

#[test]
fn whole_number_date_cells_stored_as_rk_read_as_dates() {
    let (rk, real) = rk_and_real_csv(
        &[
            (DATE_STYLE, 61.0),
            (DATE_STYLE, 366.0),
            (DATE_STYLE, 45306.0),
        ],
        false,
    );
    assert_eq!(rk, "v\n1900-03-01\n1900-12-31\n2024-01-15\n");
    assert_eq!(rk, real);
}

#[test]
fn whole_number_duration_cells_stored_as_rk_read_as_durations() {
    let (rk, real) = rk_and_real_csv(&[(DURATION_STYLE, 2.0), (DURATION_STYLE, 0.0)], false);
    assert_eq!(rk, "v\n48:00:00\n00:00:00\n");
    assert_eq!(rk, real);
}

#[test]
fn rk_date_cells_honour_the_1904_date_system() {
    let (rk, real) = rk_and_real_csv(&[(DATE_STYLE, 1.0), (DATE_STYLE, 366.0)], true);
    assert_eq!(rk, "v\n1904-01-02\n1905-01-01\n");
    assert_eq!(rk, real);
}

#[test]
fn a_column_mixing_rk_and_real_date_cells_is_one_timestamp_column() {
    let cells: [(u32, f64); 3] = [
        (DATE_STYLE, 45306.0),
        (DATE_STYLE, 45306.5),
        (DATE_STYLE, 45307.0),
    ];
    let dir = tempfile::tempdir().unwrap();
    let mut mixed = vec![row(0), record(CELL_ST, &full(0, 0, &wide("v")))];
    for (index, (style, value)) in cells.iter().enumerate() {
        mixed.push(row(index as u32 + 1));
        mixed.push(if value.fract() == 0.0 {
            record(CELL_RK, &full(0, *style, &rk_integer(*value as u32)))
        } else {
            record(CELL_REAL, &full(0, *style, &value.to_le_bytes()))
        });
    }
    let csv = to_csv(&write_xlsb(dir.path(), "mixed.xlsb", &mixed));
    let real = to_csv(&write_serials(
        dir.path(),
        "real.xlsb",
        &cells,
        false,
        false,
    ));
    assert_eq!(csv, real);
    assert!(csv.contains("2024-01-15T12:00:00"));
}

#[test]
fn negative_and_divided_by_100_rk_cells_keep_their_values() {
    let cells = [(0, -5.0), (0, 7.0)];
    let (rk, real) = rk_and_real_csv(&cells, false);
    assert_eq!(rk, "v\n-5\n7\n");
    assert_eq!(rk, real);

    let dir = tempfile::tempdir().unwrap();
    let divided = vec![
        row(0),
        record(CELL_ST, &full(0, 0, &wide("v"))),
        row(1),
        record(
            CELL_RK,
            &full(0, DATE_STYLE, &((4_530_600u32 << 2) | 3).to_le_bytes()),
        ),
        row(2),
        record(CELL_RK, &full(0, 0, &((250u32 << 2) | 3).to_le_bytes())),
    ];
    let csv = to_csv(&write_xlsb(dir.path(), "divided.xlsb", &divided));
    assert_eq!(csv, "v\n2024-01-15\n2.5\n");
}

#[test]
fn sixteen_digit_whole_seconds_read_without_stray_microseconds() {
    for (date_1904, serials, expected) in [
        (
            false,
            [35063.95833333334, 40991.88410879629],
            "v\n1995-12-30T23:00:00\n2012-03-23T21:13:07\n",
        ),
        (
            true,
            [37543.13760416667, 40099.0752199074],
            "v\n2006-10-15T03:18:09\n2013-10-14T01:48:19\n",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let cells = serials.map(|serial| (DATE_STYLE, serial));
        let book = write_serials(dir.path(), "real.xlsb", &cells, false, date_1904);
        assert_eq!(to_csv(&book), expected);
    }
}

#[test]
fn a_sixteen_digit_whole_second_names_its_header_without_stray_microseconds() {
    let dir = tempfile::tempdir().unwrap();
    let cell = |column: u32| {
        let value = 35063.95833333334f64.to_le_bytes();
        record(CELL_REAL, &full(column, DATE_STYLE, &value))
    };
    let book = write_xlsb(
        dir.path(),
        "header.xlsb",
        &[row(0), cell(0), row(1), cell(0)],
    );
    assert_eq!(to_csv(&book), "1995-12-30T23:00:00\n1995-12-30T23:00:00\n");
}

#[test]
fn a_real_microsecond_keeps_its_column_at_microseconds() {
    let dir = tempfile::tempdir().unwrap();
    let cells = [45366.43750142889, 35063.95833333334].map(|serial| (DATE_STYLE, serial));
    let book = write_serials(dir.path(), "real.xlsb", &cells, false, false);
    assert_eq!(
        to_csv(&book),
        "v\n2024-03-15T10:30:00.123456\n1995-12-30T23:00:00.000001\n"
    );
}
