use super::support::*;
use crate::xls_short_records::{bof, boundsheet, BIFF5};
use iqleb_core::OutputFormat;
use std::time::Duration;

fn read_date_with_format(container: Container, index: u16, code: &str, serial: f64) -> String {
    let book = FormatBook {
        formats: vec![format_record(index, code)],
        xfs: vec![xf_record(0), xf_record(index)],
        cells: &[(serial, 1)],
        date1904: serial < 44000.0,
    };
    convert_format_book(container, &book).unwrap().remove(0)
}

fn read_with_builtin(container: Container, index: u16, serial: f64) -> String {
    let book = FormatBook {
        formats: vec![],
        xfs: vec![xf_record(0), xf_record(index)],
        cells: &[(serial, 1)],
        date1904: false,
    };
    convert_format_book(container, &book).unwrap().remove(0)
}

#[test]
fn a_format_record_below_164_overrides_the_built_in_meaning_of_its_index() {
    for container in CONTAINERS {
        for index in [
            0, 9, 13, 27, 31, 40, 50, 51, 52, 56, 60, 61, 80, 100, 163, 383, 1000,
        ] {
            assert_eq!(
                read_date_with_format(container, index, "yyyy-mm-dd", 45306.0),
                "2024-01-15",
                "index {index}"
            );
            assert_eq!(
                read_date_with_format(container, index, "yyyy-mm-dd", 43844.0),
                "2024-01-15",
                "1904 index {index}"
            );
        }
    }
}

#[test]
fn a_remapped_format_leaves_the_numbers_and_dates_beside_it_alone() {
    let book = FormatBook {
        formats: vec![
            format_record(164, "0.00"),
            format_record(60, "yyyy-mm-dd hh:mm:ss"),
        ],
        xfs: vec![xf_record(0), xf_record(164), xf_record(60), xf_record(14)],
        cells: &[(45306.5, 1), (45306.5, 2), (45306.5, 3), (7.0, 0)],
        date1904: false,
    };
    for container in CONTAINERS {
        assert_eq!(
            convert_format_book(container, &book).unwrap(),
            ["45306.5", "2024-01-15T12:00:00", "2024-01-15T12:00:00", "7"]
        );
    }
}

#[test]
fn a_duration_format_record_below_164_reads_as_a_duration() {
    for container in CONTAINERS {
        assert_eq!(
            read_date_with_format(container, 60, "[h]:mm:ss", 1.5),
            "36:00:00"
        );
    }
}

#[test]
fn a_built_in_index_without_a_format_record_keeps_its_classification() {
    for container in CONTAINERS {
        for index in [14, 15, 22, 27, 31, 36, 45, 47, 50, 57] {
            assert_eq!(
                read_with_builtin(container, index, 45306.0),
                "2024-01-15",
                "index {index}"
            );
        }
        for index in [71, 81, 163] {
            assert_eq!(
                read_with_builtin(container, index, 45306.0),
                "45306",
                "index {index}"
            );
        }
        assert_eq!(read_with_builtin(container, 46, 1.5), "36:00:00");
    }
}

#[test]
fn two_format_records_for_one_index_leave_the_file_untouched() {
    let book = FormatBook {
        formats: vec![format_record(60, "yyyy-mm-dd"), format_record(60, "0.00")],
        xfs: vec![xf_record(0), xf_record(60)],
        cells: &[(45306.0, 1)],
        date1904: false,
    };
    for container in CONTAINERS {
        assert_eq!(convert_format_book(container, &book).unwrap(), ["45306"]);
    }
}

#[test]
fn a_truncated_xf_record_leaves_the_file_to_calamine() {
    let book = FormatBook {
        formats: vec![format_record(60, "yyyy-mm-dd")],
        xfs: vec![xf_record(0), record(0x00E0, &[0, 0])],
        cells: &[(45306.0, 0)],
        date1904: false,
    };
    for container in CONTAINERS {
        assert!(convert_format_book(container, &book).is_err());
    }
}

#[test]
fn a_file_with_no_free_format_index_reads_its_format_record_unmoved() {
    let book = FormatBook {
        formats: (164..=382)
            .map(|index| format_record(index, "0.0"))
            .chain([format_record(60, "yyyy-mm-dd")])
            .collect(),
        xfs: vec![xf_record(0), xf_record(60)],
        cells: &[(45306.0, 1)],
        date1904: false,
    };
    for container in CONTAINERS {
        assert_eq!(
            convert_format_book(container, &book).unwrap(),
            ["2024-01-15"]
        );
    }
}

#[test]
fn a_hundred_thousand_format_records_and_a_million_xf_records_finish_promptly() {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let distinct = (0..=u16::MAX).map(|index| format_record(index, "yyyy-mm-dd"));
        let repeated = (0..100_000 - 65_536).map(|_| format_record(60, "yyyy-mm-dd"));
        let book = FormatBook {
            formats: distinct.chain(repeated).collect(),
            xfs: (0..1_000_000)
                .map(|n: u32| record(0x00E0, &[0, 0, n as u8, (n >> 8) as u8]))
                .collect(),
            cells: &[(45306.0, 1)],
            date1904: false,
        };
        let started = std::time::Instant::now();
        let _ = convert_format_book(padded_compound, &book);
        sender.send(started.elapsed()).unwrap();
    });
    let elapsed = receiver.recv_timeout(Duration::from_secs(120)).unwrap();
    assert!(elapsed < Duration::from_secs(60), "{elapsed:?}");
}

fn biff5_format_stream(
    formats: &[(u16, &str)],
    xfs: &[u16],
    cells: &[(f64, usize)],
    date1904: bool,
) -> Vec<u8> {
    let mut stream = bof(BIFF5, 5);
    stream.extend(record(0x0022, &u16::from(date1904).to_le_bytes()));
    for (index, code) in formats {
        let mut data = index.to_le_bytes().to_vec();
        data.push(code.len() as u8);
        data.extend(code.bytes());
        stream.extend(record(0x041E, &data));
    }
    for index in xfs {
        let mut data = vec![0, 0];
        data.extend(index.to_le_bytes());
        data.extend([0; 12]);
        stream.extend(record(0x00E0, &data));
    }
    let length = stream.len() + boundsheet(BIFF5, 0).len() + 4;
    stream.extend(boundsheet(BIFF5, length));
    stream.extend(record(0x000A, &[]));
    stream.extend(bof(BIFF5, 0x10));
    let mut dimensions = 0u16.to_le_bytes().to_vec();
    dimensions.extend((cells.len() as u16 + 1).to_le_bytes());
    dimensions.extend([0, 0, 1, 0, 0, 0]);
    stream.extend(record(0x0200, &dimensions));
    stream.extend(record(0x0204, &[0, 0, 0, 0, 0, 0, 1, 0, b'd']));
    for (row, (value, xf)) in cells.iter().enumerate() {
        let mut data = (row as u16 + 1).to_le_bytes().to_vec();
        data.extend([0, 0]);
        data.extend((*xf as u16).to_le_bytes());
        data.extend(value.to_le_bytes());
        stream.extend(record(0x0203, &data));
    }
    stream.extend(record(0x000A, &[]));
    stream
}

fn convert_biff5_cells(container: Container, stream: &[u8]) -> Vec<String> {
    converted(&container(stream), OutputFormat::Csv)
        .unwrap()
        .lines()
        .skip(1)
        .map(String::from)
        .collect()
}

#[test]
fn an_excel_95_format_record_below_164_overrides_the_built_in_meaning_of_its_index() {
    for container in CONTAINERS {
        for index in [56, 60, 61, 100] {
            for (serial, date1904) in [(45306.0, false), (43844.0, true)] {
                for (code, expected) in [
                    ("yyyy-mm-dd", "2024-01-15"),
                    ("yyyy-mm-dd hh:mm:ss", "2024-01-15T12:00:00"),
                ] {
                    let stream = biff5_format_stream(
                        &[(index, code)],
                        &[0, index],
                        &[(serial + 0.5 * f64::from(code.len() > 10), 1)],
                        date1904,
                    );
                    assert_eq!(
                        convert_biff5_cells(container, &stream),
                        [expected],
                        "index {index}"
                    );
                }
            }
        }
    }
}

#[test]
fn excel_95_built_in_indexes_and_plain_numbers_keep_their_classification() {
    for container in CONTAINERS {
        let stream = biff5_format_stream(
            &[(164, "0.00")],
            &[0, 14, 22, 27, 164],
            &[
                (45306.0, 1),
                (45306.0, 2),
                (45306.0, 3),
                (45306.5, 4),
                (7.0, 0),
            ],
            false,
        );
        assert_eq!(
            convert_biff5_cells(container, &stream),
            ["2024-01-15", "2024-01-15", "2024-01-15", "45306.5", "7"]
        );
    }
}
