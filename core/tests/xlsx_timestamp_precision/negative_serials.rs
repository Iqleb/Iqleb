use super::support::*;

#[test]
fn a_1904_workbook_reads_negative_serials_as_plain_day_counts() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = workbook_of_serial_text(
        dir.path(),
        &["-1", "-1401", "-1402", "-1403", "-1459", "-5000"],
        true,
    );
    assert_eq!(
        read_back(&path),
        json_lines([
            "1903-12-31",
            "1900-03-01",
            "1900-02-28",
            "1900-02-27",
            "1900-01-02",
            "1890-04-23",
        ])
    );
}

#[test]
fn a_1904_workbook_keeps_the_time_of_day_of_a_negative_serial() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = workbook_of_serial_text(
        dir.path(),
        &["-0.75", "-1402.5", "-1403.25", "0.25", "1.5"],
        true,
    );
    assert_eq!(
        read_back(&path),
        json_lines([
            "1903-12-31T06:00:00",
            "1900-02-27T12:00:00",
            "1900-02-26T18:00:00",
            "06:00:00",
            "1904-01-02T12:00:00",
        ])
    );
}

#[test]
fn a_1900_workbook_reads_negative_serials_as_plain_day_counts_from_1899_12_30() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = workbook_of_serial_text(
        dir.path(),
        &["-5886", "-1", "-18095", "-304324", "-2", "-693593"],
        false,
    );
    assert_eq!(
        read_back(&path),
        json_lines([
            "1883-11-18",
            "1899-12-29",
            "1850-06-15",
            "1066-10-14",
            "1899-12-28",
            "0001-01-01",
        ])
    );
}

#[test]
fn a_1900_workbook_keeps_the_time_of_day_of_a_negative_serial() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = workbook_of_serial_text(dir.path(), &["-0.5", "-1.25", "-0.75", "-2.5"], false);
    assert_eq!(
        read_back(&path),
        json_lines([
            "1899-12-29T12:00:00",
            "1899-12-28T18:00:00",
            "1899-12-29T06:00:00",
            "1899-12-27T12:00:00",
        ])
    );
}

#[test]
fn the_1900_system_first_and_last_readable_days_sit_at_the_range_bounds() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = workbook_of_serial_text(
        dir.path(),
        &["-693593", "2958465", "-693594", "2958466"],
        false,
    );
    assert_eq!(
        read_back(&path),
        json_lines(["0001-01-01", "9999-12-31", "-693594", "2958466"])
    );
}

#[test]
fn the_1900_system_keeps_serials_0_through_62() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path =
        workbook_of_serial_text(dir.path(), &["0", "1", "58", "59", "60", "61", "62"], false);
    assert_eq!(
        read_back(&path),
        json_lines([
            "1899-12-31",
            "1900-01-01",
            "1900-02-27",
            "1900-02-28",
            "1900-02-28",
            "1900-03-01",
            "1900-03-02",
        ])
    );
}
