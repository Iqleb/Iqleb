use super::workbook_iso_cells::{iso_workbook, BOOKS};
use iqleb_core::{convert, inspect, ConvertOptions, IqlebError, OutputFormat};

fn csv_options(fail_on_loss: bool) -> ConvertOptions {
    ConvertOptions {
        to: OutputFormat::Csv,
        fail_on_loss,
        ..Default::default()
    }
}

fn note_for(cells: &str) -> String {
    format!("Lost detail in columns: ts ns -> us (truncated; {cells})")
}

#[test]
fn fractions_of_up_to_six_digits_or_zero_padded_beyond_raise_nothing() {
    let dir = tempfile::tempdir().unwrap();
    for book in BOOKS {
        let input = iso_workbook(
            dir.path(),
            book,
            "exact",
            &[
                "2024-01-15T10:30:00.1",
                "2024-01-15T10:30:00.123456",
                "2024-01-15T10:30:00.1234560",
                "2024-01-15T10:30:00.123456000000",
                "2024-01-15T10:30:00.123456Z",
                "2024-01-15T10:30:00.1234560+05:30",
            ],
        );
        let output = dir.path().join(format!("exact-{book:?}.csv"));

        let report = convert(&input, &output, &csv_options(true), |_| {}).unwrap();

        assert!(report.notes.is_empty(), "{book:?}: {:?}", report.notes);
        assert!(inspect(&input, None).unwrap().notes.is_empty(), "{book:?}");
    }
}

#[test]
fn fractions_beyond_six_digits_are_reported_with_the_column_and_cell_count() {
    let dir = tempfile::tempdir().unwrap();
    for (digits, count) in [
        ("1234567", "1 cell"),
        ("123456789", "1 cell"),
        ("123456789012", "1 cell"),
        ("1234560000001", "1 cell"),
    ] {
        for book in BOOKS {
            let value = format!("2024-01-15T10:30:00.{digits}");
            let input = iso_workbook(
                dir.path(),
                book,
                "dropped",
                &[&value, "2000-01-01T00:00:00"],
            );
            let output = dir.path().join(format!("dropped-{book:?}.csv"));

            let report = convert(&input, &output, &csv_options(false), |_| {}).unwrap();

            assert_eq!(report.notes, [note_for(count)], "{book:?} {digits}");
            assert_eq!(
                std::fs::read_to_string(&output).unwrap(),
                "ts\n2024-01-15T10:30:00.123456\n2000-01-01T00:00:00\n",
                "{book:?} {digits}"
            );
            assert_eq!(
                inspect(&input, None).unwrap().notes,
                [note_for(count)],
                "{book:?} {digits}"
            );
        }
    }
}

#[test]
fn the_note_counts_every_cell_and_ignores_cells_that_keep_their_digits() {
    let dir = tempfile::tempdir().unwrap();
    for book in BOOKS {
        let input = iso_workbook(
            dir.path(),
            book,
            "count",
            &[
                "2024-01-15T10:30:00.123456",
                "2024-01-15T10:30:00.1234567",
                "2024-01-15T10:30:00.123456789Z",
                "2024-01-15T10:30:00.123456999+05:30",
                "2024-01-15T10:30:00.1234560",
            ],
        );
        let output = dir.path().join(format!("count-{book:?}.csv"));

        let report = convert(&input, &output, &csv_options(false), |_| {}).unwrap();

        assert_eq!(report.notes, [note_for("3 cells")], "{book:?}");
    }
}

#[test]
fn fail_on_loss_refuses_dropped_digits_and_keeps_the_destination() {
    let dir = tempfile::tempdir().unwrap();
    for book in BOOKS {
        let input = iso_workbook(
            dir.path(),
            book,
            "strict",
            &["2024-01-15T10:30:00.123456789"],
        );
        let output = dir.path().join(format!("strict-{book:?}.csv"));
        std::fs::write(&output, "kept").unwrap();

        let error = convert(&input, &output, &csv_options(true), |_| {}).unwrap_err();

        assert!(
            matches!(&error, IqlebError::FidelityLoss { kinds, .. } if kinds == "valueDetailLost"),
            "{book:?}: {error}"
        );
        assert_eq!(std::fs::read(&output).unwrap(), b"kept", "{book:?}");
    }
}

#[test]
fn a_time_only_cell_keeps_every_digit_and_raises_nothing() {
    let dir = tempfile::tempdir().unwrap();
    for book in BOOKS {
        let input = iso_workbook(
            dir.path(),
            book,
            "time",
            &[
                "10:30:00.1234567",
                "10:30:00.1234567890123",
                "2024-01-15T10:30:00.1234567890123",
            ],
        );
        let output = dir.path().join(format!("time-{book:?}.csv"));

        let report = convert(&input, &output, &csv_options(true), |_| {}).unwrap();

        assert!(report.notes.is_empty(), "{book:?}: {:?}", report.notes);
        assert_eq!(
            std::fs::read_to_string(&output).unwrap(),
            "ts\n10:30:00.123456700\n10:30:00.1234567890123\n2024-01-15T10:30:00.1234567890123\n",
            "{book:?}"
        );
    }
}

#[test]
fn a_text_column_keeps_the_full_cell_text_and_raises_nothing() {
    let dir = tempfile::tempdir().unwrap();
    for book in BOOKS {
        let input = iso_workbook(
            dir.path(),
            book,
            "text",
            &["text:note", "2024-01-15T10:30:00.123456789"],
        );
        let output = dir.path().join(format!("text-{book:?}.csv"));

        let report = convert(&input, &output, &csv_options(true), |_| {}).unwrap();

        assert!(report.notes.is_empty(), "{book:?}: {:?}", report.notes);
        assert_eq!(
            std::fs::read_to_string(&output).unwrap(),
            "ts\nnote\n2024-01-15T10:30:00.123456789\n",
            "{book:?}"
        );
    }
}
