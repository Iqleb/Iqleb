use crate::xls_short_records::{self, bof, boundsheet, csv_of_book, label, workbook, BIFF5, BIFF8};
use crate::xls_sst_surrogate::record;

const BOF: u16 = 0x0809;
const BOUND_SHEET: u16 = 0x0085;
const CODEPAGE: u16 = 0x0042;
const DATEMODE: u16 = 0x0022;
const EXTERNSHEET: u16 = 0x0017;
const SST: u16 = 0x00FC;
const CONTINUE: u16 = 0x003C;
const EOF: u16 = 0x000A;

fn sheet(version: u16) -> Vec<u8> {
    let mut stream = bof(version, 0x10);
    stream.extend(label(version, 0, "v"));
    stream.extend(record(EOF, &[]));
    stream
}

fn csv_of(version: u16, globals: &[u8]) -> Result<String, String> {
    xls_short_records::csv_of(version, globals, &[])
}

fn assert_named_refusal(message: &str, name: &str, id: u16, length: usize) {
    assert!(message.contains("invalid-data"), "{message}");
    assert_named_record(message, name, id, length);
}

fn assert_named_record(message: &str, name: &str, id: u16, length: usize) {
    assert!(
        message.contains(&format!("the {name} record with id {id:#06x} at offset")),
        "{message}"
    );
    assert!(
        message.contains(&format!("is {length} bytes long")),
        "{message}"
    );
    assert!(!message.contains("damaged"), "{message}");
    assert!(!message.contains("could not decode"), "{message}");
}

#[test]
fn a_boundsheet_position_past_the_stream_is_refused_by_name() {
    for version in [BIFF5, BIFF8] {
        let mut stream = bof(version, 5);
        stream.extend(boundsheet(version, 99_999));
        stream.extend(record(EOF, &[]));
        let message = csv_of_book(version, &stream).unwrap_err();
        assert!(message.contains("invalid-data"), "{message}");
        assert!(
            message.contains("the BOUNDSHEET record with id 0x0085 at offset"),
            "{message}"
        );
        assert!(message.contains("99999"), "{message}");
        assert!(!message.contains("damaged"), "{message}");
    }
}

#[test]
fn a_bof_record_of_0_or_1_byte_is_refused_by_its_id_length_and_offset() {
    for version in [BIFF5, BIFF8] {
        for length in [0, 1] {
            let short = record(BOF, &vec![0; length]);
            let first = [short.clone(), workbook(version, &[], &[])].concat();
            let message = csv_of_book(version, &first).unwrap_err();
            assert_named_refusal(&message, "BOF", BOF, length);
            let message = csv_of(version, &short).unwrap_err();
            assert_named_refusal(&message, "BOF", BOF, length);
        }
    }
}

#[test]
fn a_boundsheet_record_shorter_than_visibility_and_type_is_refused_by_name() {
    for version in [BIFF5, BIFF8] {
        for length in 0..6 {
            let message = csv_of(version, &record(BOUND_SHEET, &vec![0; length])).unwrap_err();
            assert_named_refusal(&message, "BOUNDSHEET", BOUND_SHEET, length);
            assert!(
                message.contains("shorter than the 6 bytes of visibility and sheet type"),
                "{message}"
            );
        }
    }
}

#[test]
fn a_codepage_datemode_or_biff8_externsheet_record_of_0_or_1_byte_is_refused_by_name() {
    let records = [
        ("CODEPAGE", CODEPAGE, [BIFF5, BIFF8].as_slice()),
        ("DATEMODE", DATEMODE, [BIFF5, BIFF8].as_slice()),
        ("EXTERNSHEET", EXTERNSHEET, [BIFF8].as_slice()),
    ];
    for (name, id, versions) in records {
        for &version in versions {
            for length in [0, 1] {
                let message = csv_of(version, &record(id, &vec![0; length])).unwrap_err();
                assert_named_refusal(&message, name, id, length);
            }
        }
    }
}

#[test]
fn a_biff5_externsheet_record_of_0_or_1_byte_still_converts() {
    for length in [0, 1] {
        assert_eq!(
            csv_of(BIFF5, &record(EXTERNSHEET, &vec![0; length])).as_deref(),
            Ok("v\n")
        );
    }
}

fn counted_sst_of(unique: u32, body: &[u8]) -> Vec<u8> {
    let mut data = vec![0; 4];
    data.extend(unique.to_le_bytes());
    data.extend(body);
    record(SST, &data)
}

fn cut_header(flags: u8, kept: usize) -> Vec<u8> {
    let mut header = vec![1, 0, flags];
    header.extend([0; 6]);
    header.truncate(kept);
    header
}

fn header_is_cut(flags: u8, kept: usize) -> bool {
    let mut needed = 3;
    if flags & 8 != 0 {
        needed += 2;
    }
    if flags & 4 != 0 {
        needed += 4;
    }
    kept >= 3 && kept < needed
}

#[test]
fn only_an_sst_whose_first_string_header_is_cut_is_refused_by_name() {
    for flags in [0u8, 4, 8, 12, 1, 5, 9, 13] {
        for length in 8..=20 {
            let kept = length - 8;
            let read = csv_of(BIFF8, &counted_sst_of(0, &cut_header(flags, kept)));
            if header_is_cut(flags, kept) {
                assert_named_record(&read.unwrap_err(), "SST", SST, length);
            } else if let Err(message) = read {
                assert!(!message.contains("the SST record with id"), "{message}");
            }
        }
    }
}

#[test]
fn a_short_valid_sst_converts() {
    for (unique, body) in [(0, vec![]), (1, vec![0, 0, 0]), (1, vec![1, 0, 0, b'a'])] {
        assert_eq!(
            csv_of(BIFF8, &counted_sst_of(unique, &body)).as_deref(),
            Ok("v\n")
        );
    }
}

#[test]
fn an_sst_string_split_by_a_continue_record_converts() {
    let first = counted_sst_of(1, &[3, 0, 8, 1, 0]);
    let mut text = vec![0];
    text.extend(b"abc");
    text.extend([0; 4]);
    let mut globals = first;
    globals.extend(record(CONTINUE, &text));
    assert_eq!(csv_of(BIFF8, &globals).as_deref(), Ok("v\n"));

    let mut globals = counted_sst_of(1, &[3, 0, 0]);
    globals.extend(record(CONTINUE, &[0, b'a', b'b', b'c']));
    assert_eq!(csv_of(BIFF8, &globals).as_deref(), Ok("v\n"));

    let mut globals = counted_sst_of(2, &[1, 0, 0, b'a']);
    globals.extend(record(CONTINUE, &[2, 0, 0, b'b', b'c']));
    assert_eq!(csv_of(BIFF8, &globals).as_deref(), Ok("v\n"));
}

#[test]
fn a_boundsheet_position_at_the_end_of_the_stream_beside_a_readable_sheet_converts() {
    let version = BIFF8;
    let first = bof(version, 5).len();
    let head = first + 2 * boundsheet(version, 0).len() + 4;
    let mut stream = bof(version, 5);
    let end = head + sheet(version).len();
    stream.extend(boundsheet(version, end));
    stream.extend(boundsheet(version, head));
    stream.extend(record(EOF, &[]));
    stream.extend(sheet(version));
    assert_eq!(stream.len(), end);
    assert_eq!(csv_of_book(version, &stream).as_deref(), Ok("v\n"));
}
