use super::support::*;

fn converted(version: u8, fields: &[Field], cell: Vec<u8>) -> String {
    let dir = tempfile::tempdir().unwrap();
    let path = write(
        dir.path(),
        "t.dbf",
        &table(version, 0x03, fields, &[record(0x20, &[cell])]),
    );
    dbf_csv(&path)
}

#[test]
fn a_date_of_zeros_reads_as_empty() {
    let csv = converted(0x03, &[field("D", b'D', 8, 0)], b"00000000".to_vec());
    assert_eq!(csv, "D\n\"\"\n");
}

#[test]
fn a_foxpro_datetime_at_midnight_reads() {
    let mut stamp = 2_451_545i32.to_le_bytes().to_vec();
    stamp.extend_from_slice(&0i32.to_le_bytes());
    let csv = converted(0x30, &[field("AT", b'T', 8, 0)], stamp);
    assert_eq!(csv, "AT\n2000-01-01T00:00:00\n");
}

#[test]
fn a_zero_currency_has_no_sign() {
    let csv = converted(
        0x30,
        &[field("CASH", b'Y', 8, 0)],
        0i64.to_le_bytes().to_vec(),
    );
    assert_eq!(csv, "CASH\n0.0000\n");
}

#[test]
fn a_foxpro_datetime_of_zeros_reads_as_empty() {
    let csv = converted(0x30, &[field("AT", b'T', 8, 0)], vec![0u8; 8]);
    assert_eq!(csv, "AT\n\"\"\n");
}

#[test]
fn asterisk_filled_numbers_read_as_empty() {
    let fields = [
        field("I", b'N', 10, 0),
        field("D", b'N', 24, 15),
        field("F", b'F', 20, 10),
    ];
    let dir = tempfile::tempdir().unwrap();
    let path = write(
        dir.path(),
        "t.dbf",
        &table(
            0x03,
            0x03,
            &fields,
            &[record(
                0x20,
                &[vec![b'*'; 10], vec![b'*'; 24], vec![b'*'; 20]],
            )],
        ),
    );
    assert_eq!(dbf_csv(&path), "I,D,F\n,,\n");
}
