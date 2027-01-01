use super::support::*;

fn column(version: u8, field: Field, cells: &[&[u8]]) -> Vec<u8> {
    let rows: Vec<_> = cells
        .iter()
        .map(|cell| record(0x20, &[cell.to_vec()]))
        .collect();
    table(version, 0x03, &[field], &rows)
}

fn csv(bytes: &[u8]) -> String {
    let dir = tempfile::tempdir().unwrap();
    dbf_csv(&write(dir.path(), "t.dbf", bytes))
}

fn refused(bytes: Vec<u8>) -> String {
    let dir = tempfile::tempdir().unwrap();
    refusal(&write(dir.path(), "t.dbf", &bytes), &Default::default())
}

fn stamp(day: i32, millis: i32) -> Vec<u8> {
    [day.to_le_bytes(), millis.to_le_bytes()].concat()
}

#[test]
fn a_foxpro_datetime_with_day_zero_or_of_spaces_is_null() {
    let cells = [
        stamp(0, 0),
        stamp(0, 3),
        b"        ".to_vec(),
        stamp(2_451_545, 0),
    ];
    let cells: Vec<&[u8]> = cells.iter().map(Vec::as_slice).collect();
    assert_eq!(
        csv(&column(0x30, field("T", b'T', 8, 0), &cells)),
        "T\n\"\"\n\"\"\n\"\"\n2000-01-01T00:00:00\n"
    );
}

#[test]
fn zero_bytes_are_an_empty_cell_or_padding_after_a_number_or_date() {
    let zeros = [0u8; 8];
    for (kind, decimals, stored, read) in [
        (b'N', 0, b"12\0\0\0\0\0\0", "12"),
        (b'N', 0, b"  12 \0\0\0", "12"),
        (b'N', 2, b"1.50\0\0\0\0", "1.50"),
        (b'F', 2, b"1.5\0\0\0\0\0", "1.5"),
        (b'D', 0, b"20000229", "2000-02-29"),
    ] {
        assert_eq!(
            csv(&column(
                0x03,
                field("V", kind, 8, decimals),
                &[&zeros, stored]
            )),
            format!("V\n\"\"\n{read}\n")
        );
    }
}

#[test]
fn a_digit_after_a_zero_byte_is_still_refused() {
    for (kind, decimals) in [(b'N', 0), (b'N', 2), (b'F', 2), (b'D', 0)] {
        let message = refused(column(
            0x03,
            field("V", kind, 8, decimals),
            &[b"12\x003\0\0\0\0"],
        ));
        assert!(message.contains("record 1, field 'V'"), "{message}");
    }
}

#[test]
fn a_memo_number_of_zero_bytes_is_null_and_zero_bytes_after_it_are_padding() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = column(
        0x83,
        field("M", b'M', 10, 0),
        &[&[0; 10], b"1\0\0\0\0\0\0\0\0\0", b"         1"],
    );
    let path = write(dir.path(), "notes.dbf", &bytes);
    let mut memo = vec![0u8; 512];
    memo.extend(pad(b"kept\x1a\x1a", 512));
    write(dir.path(), "notes.dbt", &memo);
    assert_eq!(dbf_csv(&path), "M\n\"\"\nkept\nkept\n");
}

#[test]
fn a_numeric_cell_in_scientific_notation_reads_as_its_exact_value() {
    for (length, decimals, stored, read) in [
        (12, 0, "1.23E+15", "1230000000000000"),
        (12, 0, "-1.50e1", "-15"),
        (12, 0, "1200E-2", "12"),
        (12, 0, "0E5", "0"),
        (12, 2, "1.23E+15", "1230000000000000"),
        (12, 2, "-1.25E-3", "-0.00125"),
        (12, 2, "12.345E1", "123.45"),
        (12, 2, ".5E0", "0.5"),
        (12, 2, "0012E-1", "1.2"),
        (20, 0, "1.234567890123E+19", "12345678901230000000"),
    ] {
        assert_eq!(
            csv(&column(
                0x03,
                field("N", b'N', length, decimals),
                &[&right(stored, length as usize)]
            )),
            format!("N\n{read}\n"),
            "{stored}"
        );
    }
}

#[test]
fn a_scientific_cell_that_its_column_cannot_hold_exactly_is_refused() {
    for (decimals, stored) in [
        (0, "1.5E0"),
        (0, "15E-1"),
        (0, "1E19"),
        (0, "1E"),
        (0, "E5"),
        (0, "1E2E3"),
        (2, "1E1.5"),
        (2, "1E309"),
        (2, "1E-309"),
        (0, "1E-2147483648"),
        (2, "1E-2147483648"),
        (2, "1E99999999999"),
    ] {
        let message = refused(column(
            0x03,
            field("N", b'N', 14, decimals),
            &[&right(stored, 14)],
        ));
        assert!(
            message.contains(&format!("record 1, field 'N': '{stored}'")),
            "{message}"
        );
    }
}
