use super::*;
use calamine::ExcelDateTimeType;

fn alone(cell: &Data) -> Option<String> {
    cell_to_string(cell, TemporalColumn::of(std::slice::from_ref(cell)))
}

fn serial(text: &str, kind: ExcelDateTimeType) -> Data {
    Data::DateTime(ExcelDateTime::new(text.parse().unwrap(), kind, false))
}

#[test]
fn only_a_whole_millisecond_written_to_sixteen_digits_fits_a_millisecond_column() {
    for text in [
        "45366",
        "45366.5",
        "45366.04166666666",
        "45366.55301422453",
        "32768.00001157407",
        "1000000.000976562",
        "45366.520833333336",
    ] {
        let cell = serial(text, ExcelDateTimeType::DateTime);
        assert!(fits_a_millisecond_column(&cell), "{text}");
    }
    for text in ["45366.43750142889", "45366.00000000001"] {
        let cell = serial(text, ExcelDateTimeType::DateTime);
        assert!(!fits_a_millisecond_column(&cell), "{text}");
    }
}

#[test]
fn cells_that_are_not_datetime_serials_leave_a_millisecond_column_alone() {
    for cell in [
        Data::Empty,
        Data::Float(45366.43750142889),
        Data::String("2024-03-15".into()),
        Data::DateTimeIso("2024-03-15T00:59:59.999999".into()),
        serial("0.43750142889", ExcelDateTimeType::TimeDelta),
    ] {
        assert!(fits_a_millisecond_column(&cell), "{cell:?}");
    }
}

fn raw(value: f64, kind: ExcelDateTimeType) -> Data {
    Data::DateTime(ExcelDateTime::new(value, kind, false))
}

fn edt(value: f64, kind: ExcelDateTimeType) -> ExcelDateTime {
    ExcelDateTime::new(value, kind, false)
}

fn dated(value: f64, is_1904: bool) -> Data {
    Data::DateTime(ExcelDateTime::new(
        value,
        ExcelDateTimeType::DateTime,
        is_1904,
    ))
}

#[test]
fn each_date_system_keeps_serials_from_the_first_to_the_last_calendar_day() {
    for (is_1904, first, last) in [
        (false, -693_593.0, 2_958_465.0),
        (true, -695_055.0, 2_957_003.0),
    ] {
        let text = |serial: f64| alone(&dated(serial, is_1904)).unwrap();
        assert!(text(first).starts_with("0001-01-01"), "{is_1904}");
        assert!(text(last).starts_with("9999-12-31"), "{is_1904}");
        assert!(text(last + 0.999).starts_with("9999-12-31"), "{is_1904}");
        for serial in [first, last, last + 0.999] {
            assert!(!is_out_of_range_serial(&dated(serial, is_1904)));
        }
        for serial in [first - 1.0, first - 0.5, last + 1.0] {
            assert!(is_out_of_range_serial(&dated(serial, is_1904)));
            assert_eq!(text(serial), format!("{serial}"), "{is_1904}");
        }
    }
}

#[test]
fn durations_keep_the_same_bounds_in_both_date_systems() {
    for is_1904 in [false, true] {
        let duration = |serial: f64| {
            Data::DateTime(ExcelDateTime::new(
                serial,
                ExcelDateTimeType::TimeDelta,
                is_1904,
            ))
        };
        assert!(!is_out_of_range_serial(&duration(2_958_465.0)));
        assert!(!is_out_of_range_serial(&duration(-693_594.0)));
        assert!(is_out_of_range_serial(&duration(2_958_466.0)));
        assert!(is_out_of_range_serial(&duration(-693_595.0)));
    }
}

#[test]
fn out_of_range_serials_never_panic_and_become_text() {
    for (value, kind, text) in [
        (-2e11, ExcelDateTimeType::DateTime, "-200000000000"),
        (-1e11, ExcelDateTimeType::DateTime, "-100000000000"),
        (1e15, ExcelDateTimeType::DateTime, "1000000000000000"),
        (-1e15, ExcelDateTimeType::TimeDelta, "-1000000000000000"),
        (1e15, ExcelDateTimeType::TimeDelta, "1000000000000000"),
        (-693_595.0, ExcelDateTimeType::DateTime, "-693595"),
        (2_958_466.0, ExcelDateTimeType::DateTime, "2958466"),
        (f64::NAN, ExcelDateTimeType::DateTime, "NaN"),
    ] {
        let cell = raw(value, kind);
        assert_eq!(precise_datetime(&edt(value, kind), false), None, "{value}");
        assert_eq!(precise_datetime(&edt(value, kind), true), None, "{value}");
        assert!(matches!(kind_of(&cell), ColKind::Str), "{value}");
        assert_eq!(alone(&cell).as_deref(), Some(text));
        assert_eq!(cell_datetime(&cell, false).unwrap(), None);
    }
}

#[test]
fn serials_at_the_range_bounds_stay_decoded() {
    for value in [-693_593.0, 2_958_465.0, 2_958_465.999_988_426] {
        let cell = raw(value, ExcelDateTimeType::DateTime);
        assert!(precise_datetime(&edt(value, ExcelDateTimeType::DateTime), false).is_some());
        assert!(matches!(kind_of(&cell), ColKind::Date | ColKind::Timestamp));
    }
}

#[test]
fn in_range_serial_output_is_unchanged() {
    let cell = raw(45000.0, ExcelDateTimeType::DateTime);
    assert!(matches!(kind_of(&cell), ColKind::Date));
    assert_eq!(alone(&cell).as_deref(), Some("2023-03-15"));
    let duration = raw(1.5, ExcelDateTimeType::TimeDelta);
    assert_eq!(alone(&duration).as_deref(), Some("36:00:00"));
}

fn time(hour: u32, minute: u32, second: u32, micro: u32) -> NaiveTime {
    NaiveTime::from_hms_micro_opt(hour, minute, second, micro).unwrap()
}

#[test]
fn iso_durations_under_a_day_parse_to_a_time_of_day() {
    for (text, expected) in [
        ("PT06H00M00S", time(6, 0, 0, 0)),
        ("PT6H", time(6, 0, 0, 0)),
        ("PT22H30M", time(22, 30, 0, 0)),
        ("PT45M", time(0, 45, 0, 0)),
        ("PT0S", time(0, 0, 0, 0)),
        ("PT00H00M00.5S", time(0, 0, 0, 500_000)),
        ("PT23H59M59.999999S", time(23, 59, 59, 999_999)),
    ] {
        assert_eq!(iso_duration_time(text), Some(expected), "{text}");
    }
}

#[test]
fn iso_durations_of_a_day_or_more_negative_or_malformed_stay_text() {
    for text in [
        "PT24H00M00S",
        "PT30H00M00S",
        "PT100H30M00S",
        "PT1440M",
        "PT3000000H01M00S",
        "-PT06H00M00S",
        "PT-6H",
        "P1DT06H00M00S",
        "PT",
        "PT06",
        "PT06M06H",
        "PT6H6H",
        "PT.S",
        "06:00:00",
        "",
    ] {
        assert_eq!(iso_duration_time(text), None, "{text}");
        let cell = Data::DurationIso(text.into());
        assert!(matches!(kind_of(&cell), ColKind::Str), "{text}");
        assert_eq!(alone(&cell).as_deref(), Some(text));
        assert_eq!(cell_datetime(&cell, false).unwrap(), None);
    }
}

#[test]
fn a_duration_under_a_day_matches_the_same_time_stored_as_a_serial() {
    let duration = Data::DurationIso("PT06H00M00S".into());
    let serial = raw(0.25, ExcelDateTimeType::DateTime);
    assert!(matches!(kind_of(&duration), ColKind::Str));
    assert!(matches!(kind_of(&serial), ColKind::Str));
    assert_eq!(alone(&duration).as_deref(), Some("06:00:00"));
    assert_eq!(alone(&duration), alone(&serial));
}

#[test]
fn iso_text_cells_classify_and_print_like_serial_cells() {
    for (text, kind_is_date, printed) in [
        ("2024-01-15", true, "2024-01-15"),
        ("2024-01-15T00:00:00", true, "2024-01-15"),
        ("2024-01-15T00:00:00Z", true, "2024-01-15"),
        ("2024-01-15Z", true, "2024-01-15"),
        ("2024-01-15+02:00", true, "2024-01-15"),
        ("2024-01-15-05:30", true, "2024-01-15"),
        ("2024-01-15T06:00:00", false, "2024-01-15T06:00:00"),
        (
            "2024-01-15T00:00:00+02:00",
            false,
            "2024-01-15T00:00:00+02:00",
        ),
        (
            "2024-01-15T02:00:00+02:00",
            false,
            "2024-01-15T02:00:00+02:00",
        ),
        (
            "2024-01-14T20:00:00-04:00",
            false,
            "2024-01-14T20:00:00-04:00",
        ),
    ] {
        let cell = Data::DateTimeIso(text.into());
        assert_eq!(
            matches!(kind_of(&cell), ColKind::Date),
            kind_is_date,
            "{text}"
        );
        assert_eq!(alone(&cell).as_deref(), Some(printed));
        assert!(cell_datetime(&cell, false).unwrap().is_some(), "{text}");
    }
}

#[test]
fn iso_time_only_cells_accept_hh_mm_and_a_zone_designator() {
    for (text, printed) in [
        ("06:00", "06:00:00"),
        ("06:00:00", "06:00:00"),
        ("06:00:00Z", "06:00:00"),
        ("06:00:00+02:00", "06:00:00"),
        ("06:00-05:30", "06:00:00"),
        ("06:00Z", "06:00:00"),
        ("00:00:00", "00:00:00"),
        ("22:30:00.25", "22:30:00.250"),
        ("22:30:00.123456789", "22:30:00.123456789"),
    ] {
        let cell = Data::DateTimeIso(text.into());
        assert!(matches!(kind_of(&cell), ColKind::Str), "{text}");
        assert_eq!(alone(&cell).as_deref(), Some(printed), "{text}");
    }
}

#[test]
fn iso_text_that_is_no_date_or_time_is_refused_without_a_path() {
    for text in [
        "2024-01-15X",
        "2024-01-15+2",
        "25:00:00",
        "6:00",
        "yesterday",
    ] {
        let error = cell_datetime(&Data::DateTimeIso(text.into()), false).unwrap_err();
        let IqlebError::ReadFailed { path, .. } = &error else {
            panic!("{error}");
        };
        assert!(path.is_empty(), "{text}");
        let named = with_workbook_path(error, Path::new("book.xlsx"));
        assert!(named.to_string().contains("book.xlsx"), "{text}");
    }
}

#[test]
fn a_time_only_serial_reads_the_same_in_the_1904_date_system() {
    for value in [0.25, 0.9375, 0.0, 0.5] {
        let in_1900 = ExcelDateTime::new(value, ExcelDateTimeType::DateTime, false);
        let in_1904 = ExcelDateTime::new(value, ExcelDateTimeType::DateTime, true);
        assert_eq!(
            precise_datetime(&in_1904, false),
            precise_datetime(&in_1900, false),
            "{value}"
        );
    }
    let with_date = ExcelDateTime::new(1.25, ExcelDateTimeType::DateTime, true);
    assert_eq!(
        precise_datetime(&with_date, false)
            .unwrap()
            .date()
            .to_string(),
        "1904-01-02"
    );
}
