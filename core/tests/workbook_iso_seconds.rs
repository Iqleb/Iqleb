use super::workbook_iso_cells::{iso_workbook, BOOKS};
use crate::common::options::options_for;
use iqleb_core::{convert, inspect, OutputFormat};

const REFUSAL: &str = "is not a date or date-time value Iqleb recognizes";

#[test]
fn seconds_up_to_59_read_with_and_without_a_fraction_or_zone() {
    let dir = tempfile::tempdir().unwrap();
    for book in BOOKS {
        let input = iso_workbook(
            dir.path(),
            book,
            "ok",
            &[
                "2024-01-15T10:30:59",
                "2024-01-15T10:30:59.5",
                "2024-01-15T10:30:59Z",
                "2024-01-15T10:30:59+05:30",
                "2024-01-15T10:30:00",
            ],
        );
        let output = dir.path().join(format!("ok-{book:?}.csv"));
        convert(&input, &output, &options_for(OutputFormat::Csv), |_| {}).unwrap();
        assert_eq!(
            std::fs::read_to_string(&output).unwrap(),
            "ts\n2024-01-15T10:30:59\n2024-01-15T10:30:59.500\n2024-01-15T10:30:59\n2024-01-15T05:00:59\n2024-01-15T10:30:00\n",
            "{book:?}"
        );
    }
}

#[test]
fn seconds_of_60_or_more_are_refused_and_the_destination_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    for book in BOOKS {
        for value in [
            "2016-12-31T23:59:60",
            "2024-01-15T10:30:60",
            "2024-01-15T10:59:60.5",
            "2024-01-15T10:30:60Z",
            "2024-01-15T23:59:60+05:30",
            "2024-01-15T00:00:60",
            "2024-01-15T10:30:61",
        ] {
            let input = iso_workbook(dir.path(), book, "bad", &["2000-01-01T00:00:00", value]);
            let output = dir.path().join(format!("bad-{book:?}.csv"));
            std::fs::write(&output, "kept").unwrap();

            let error =
                convert(&input, &output, &options_for(OutputFormat::Csv), |_| {}).unwrap_err();

            let message = error.to_string();
            assert!(
                message.contains(value) && message.contains(REFUSAL),
                "{book:?} {value}: {message}"
            );
            assert_eq!(std::fs::read(&output).unwrap(), b"kept", "{book:?} {value}");
        }
    }
}

#[test]
fn a_time_only_cell_with_seconds_of_60_is_refused_alone() {
    let dir = tempfile::tempdir().unwrap();
    for book in BOOKS {
        let input = iso_workbook(dir.path(), book, "time", &["10:30:60"]);
        let output = dir.path().join(format!("time-{book:?}.csv"));
        let error = convert(&input, &output, &options_for(OutputFormat::Csv), |_| {}).unwrap_err();
        assert!(error.to_string().contains("10:30:60"), "{book:?}: {error}");
    }
}

#[test]
fn a_time_only_cell_with_seconds_of_60_beside_a_time_is_kept_as_written() {
    let dir = tempfile::tempdir().unwrap();
    for book in BOOKS {
        let input = iso_workbook(dir.path(), book, "beside", &["10:30:59", "10:30:60"]);
        let output = dir.path().join(format!("beside-{book:?}.csv"));
        convert(&input, &output, &options_for(OutputFormat::Csv), |_| {}).unwrap();
        assert_eq!(
            std::fs::read_to_string(&output).unwrap(),
            "ts\n10:30:59\n10:30:60\n",
            "{book:?}"
        );
    }
}

#[test]
fn inspect_refuses_a_column_whose_sampled_cell_has_seconds_of_60() {
    let dir = tempfile::tempdir().unwrap();
    for book in BOOKS {
        let input = iso_workbook(dir.path(), book, "inspect", &["2024-01-15T10:30:60"]);
        let error = inspect(&input, None).unwrap_err();
        assert!(error.to_string().contains(REFUSAL), "{book:?}: {error}");
    }
}
