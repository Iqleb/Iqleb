use super::support::*;

fn read_serials_with_builtin_date_format(
    container: Container,
    serials: &[f64],
    date1904: bool,
) -> Vec<String> {
    read_serials(container, vec![], 14, date1904, serials)
}

#[test]
fn a_1904_workbook_reads_negative_serials_as_plain_day_counts() {
    for container in CONTAINERS {
        assert_eq!(
            read_serials_with_builtin_date_format(
                container,
                &[-1.0, -1401.0, -1402.0, -1403.0, -1459.0, -5000.0],
                true
            ),
            [
                "1903-12-31",
                "1900-03-01",
                "1900-02-28",
                "1900-02-27",
                "1900-01-02",
                "1890-04-23"
            ]
        );
    }
}

#[test]
fn serials_are_bounded_by_the_calendar_limits_of_the_workbooks_date_system() {
    for container in CONTAINERS {
        for (date1904, first, last) in [
            (false, -693_593.0, 2_958_465.0),
            (true, -695_055.0, 2_957_003.0),
        ] {
            assert_eq!(
                read_serials_with_builtin_date_format(container, &[first, last], date1904),
                ["0001-01-01", "9999-12-31"],
                "{date1904}"
            );
            assert_eq!(
                read_serials_with_builtin_date_format(
                    container,
                    &[last, first - 1.0, last + 1.0],
                    date1904
                ),
                [
                    "9999-12-31".to_string(),
                    format!("{}", first - 1.0),
                    format!("{}", last + 1.0)
                ],
                "{date1904}"
            );
        }
    }
}

fn kept_serial_count(container: Container, serials: &[f64], date1904: bool) -> Option<u64> {
    let cells: Vec<(f64, usize)> = serials.iter().map(|serial| (*serial, 1)).collect();
    let book = FormatBook {
        formats: vec![],
        xfs: vec![xf_record(0), xf_record(14)],
        cells: &cells,
        date1904,
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.xls");
    std::fs::write(&path, container(&book.stream())).unwrap();
    let info = iqleb_core::inspect(&path, None).unwrap();
    info.note_details.first().and_then(|detail| detail.count)
}

#[test]
fn only_serials_outside_the_date_systems_range_add_the_kept_serials_note() {
    for container in CONTAINERS {
        for (date1904, first, last) in [
            (false, -693_593.0, 2_958_465.0),
            (true, -695_055.0, 2_957_003.0),
        ] {
            let serials = [first, last, first - 1.0, last + 1.0];
            assert_eq!(kept_serial_count(container, &serials, date1904), Some(2));
            assert_eq!(kept_serial_count(container, &serials[..2], date1904), None);
        }
    }
}

#[test]
fn the_1900_system_keeps_serials_59_60_and_61() {
    for container in CONTAINERS {
        assert_eq!(
            read_serials_with_builtin_date_format(container, &[1.0, 59.0, 60.0, 61.0, 62.0], false),
            [
                "1900-01-01",
                "1900-02-28",
                "1900-02-28",
                "1900-03-01",
                "1900-03-02"
            ]
        );
    }
}

#[test]
fn a_1900_workbook_reads_negative_serials_as_plain_day_counts_from_1899_12_30() {
    for container in CONTAINERS {
        assert_eq!(
            read_serials_with_builtin_date_format(
                container,
                &[-5886.0, -1.0, -18095.0, -304324.0, -2.0, -693593.0],
                false
            ),
            [
                "1883-11-18",
                "1899-12-29",
                "1850-06-15",
                "1066-10-14",
                "1899-12-28",
                "0001-01-01"
            ]
        );
    }
}

#[test]
fn the_1900_system_keeps_serials_0_and_58() {
    for container in CONTAINERS {
        assert_eq!(
            read_serials_with_builtin_date_format(container, &[0.0, 58.0], false),
            ["1899-12-31", "1900-02-27"]
        );
    }
}

fn read_serials(
    container: Container,
    formats: Vec<Vec<u8>>,
    format_index: u16,
    date1904: bool,
    serials: &[f64],
) -> Vec<String> {
    let cells: Vec<(f64, usize)> = serials.iter().map(|serial| (*serial, 1)).collect();
    let book = FormatBook {
        formats,
        xfs: vec![xf_record(0), xf_record(format_index)],
        cells: &cells,
        date1904,
    };
    convert_format_book(container, &book).unwrap()
}

#[test]
fn serial_zero_with_a_date_only_format_is_the_1904_epoch_day() {
    let formats: [(u16, Option<&str>); 5] = [
        (14, None),
        (15, None),
        (17, None),
        (164, Some("yyyy-mm-dd")),
        (165, Some("d-mmm-yy")),
    ];
    for container in CONTAINERS {
        for (index, code) in formats {
            let records = code.map(|code| format_record(index, code)).into_iter();
            assert_eq!(
                read_serials(
                    container,
                    records.collect(),
                    index,
                    true,
                    &[0.0, 1.0, 45000.0]
                ),
                ["1904-01-01", "1904-01-02", "2027-03-16"],
                "index {index}"
            );
        }
    }
}

#[test]
fn serial_zero_with_a_time_format_stays_a_time_of_day_in_1904() {
    for container in CONTAINERS {
        for code in [
            "h:mm:ss",
            "hh:mm AM/PM",
            "yyyy-mm-dd hh:mm",
            "d-mmm-yy h:mm",
        ] {
            assert_eq!(
                read_serials(
                    container,
                    vec![format_record(164, code)],
                    164,
                    true,
                    &[0.0, 0.25]
                ),
                ["00:00:00", "06:00:00"],
                "{code}"
            );
        }
        assert_eq!(
            read_serials(
                container,
                vec![format_record(164, "[h]:mm")],
                164,
                true,
                &[0.0, 1.5]
            ),
            ["00:00:00", "36:00:00"]
        );
    }
}

#[test]
fn serial_zero_beside_a_time_is_midnight_in_the_1900_system_whatever_the_format() {
    for container in CONTAINERS {
        for code in ["yyyy-mm-dd", "h:mm:ss", "yyyy-mm-dd hh:mm"] {
            assert_eq!(
                read_serials(
                    container,
                    vec![format_record(164, code)],
                    164,
                    false,
                    &[0.0, 0.5]
                ),
                ["00:00:00", "12:00:00"],
                "{code}"
            );
        }
    }
}

const WHOLE_SECONDS: [(bool, [f64; 3], [&str; 3]); 2] = [
    (
        false,
        [35063.95833333334, 41468.98748842593, 40991.88410879629],
        [
            "1995-12-30T23:00:00",
            "2013-07-13T23:41:59",
            "2012-03-23T21:13:07",
        ],
    ),
    (
        true,
        [37543.13760416667, 40099.0752199074, 36678.56493055556],
        [
            "2006-10-15T03:18:09",
            "2013-10-14T01:48:19",
            "2004-06-02T13:33:30",
        ],
    ),
];

#[test]
fn sixteen_digit_whole_seconds_read_without_stray_microseconds() {
    for container in CONTAINERS {
        for (date1904, serials, expected) in WHOLE_SECONDS {
            assert_eq!(
                read_serials_with_builtin_date_format(container, &serials, date1904),
                expected
            );
        }
    }
}

#[test]
fn a_real_microsecond_keeps_its_column_at_microseconds() {
    for container in CONTAINERS {
        assert_eq!(
            read_serials_with_builtin_date_format(
                container,
                &[45366.43750142889, 35063.95833333334],
                false
            ),
            ["2024-03-15T10:30:00.123456", "1995-12-30T23:00:00.000001"]
        );
    }
}
