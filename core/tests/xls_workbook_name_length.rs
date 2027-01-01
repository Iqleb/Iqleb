use crate::xls_flipped_bytes::{convert_bytes, fixture};

const FIXTURE: &str = "xls/byte_order_marks_sheets.xls";
const NAME_LENGTH_OFFSET: usize = 5312;

#[test]
fn a_stream_with_another_name_is_not_reported_as_a_wrong_workbook_name_length() {
    let mut bytes = fixture(FIXTURE);
    bytes[NAME_LENGTH_OFFSET - 64] = b'X';
    let message = convert_bytes(&bytes).unwrap_err().to_string();
    assert!(
        !message.contains("name length that does not match its name"),
        "{message}"
    );
}

fn with_decoy_before_the_stream(name: &[u8]) -> Vec<u8> {
    let workbook = NAME_LENGTH_OFFSET - 64;
    let mut bytes = fixture(FIXTURE);
    bytes.copy_within(workbook..workbook + 128, workbook + 128);
    bytes[workbook - 128 + 76..workbook - 128 + 80].copy_from_slice(&2u32.to_le_bytes());
    let decoy = &mut bytes[workbook..workbook + 128];
    decoy[..64].fill(0);
    decoy[..name.len()].copy_from_slice(name);
    decoy[64..66].copy_from_slice(&64u16.to_le_bytes());
    decoy[66] = 1;
    decoy[76..80].copy_from_slice(&u32::MAX.to_le_bytes());
    decoy[116..124].fill(0);
    bytes
}

#[test]
fn a_storage_named_workbook_with_trailing_nuls_before_the_stream_is_not_read() {
    let expected = convert_bytes(&fixture(FIXTURE)).unwrap();
    let name: Vec<u8> = "workbook"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let bytes = with_decoy_before_the_stream(&name);
    assert_eq!(convert_bytes(&bytes).unwrap(), expected);
}

#[test]
fn a_decoy_name_behind_a_byte_order_mark_is_not_read() {
    let expected = convert_bytes(&fixture(FIXTURE)).unwrap();
    let utf8 = [&[0xEF, 0xBB, 0xBF][..], b"Workbook"].concat();
    let big_endian = [0xFE, 0xFF]
        .into_iter()
        .chain("workBook".encode_utf16().flat_map(u16::to_be_bytes))
        .collect();
    let little_endian = [0xFF, 0xFE]
        .into_iter()
        .chain("WORKBOOK".encode_utf16().flat_map(u16::to_le_bytes))
        .collect();
    for name in [utf8, big_endian, little_endian] {
        let bytes = with_decoy_before_the_stream(&name);
        assert_eq!(convert_bytes(&bytes).unwrap(), expected, "{name:?}");
    }
}

#[test]
fn an_unreadable_workbook_stream_is_refused_rather_than_read_from_a_book_stream() {
    let mut bytes = fixture(FIXTURE);
    let workbook = NAME_LENGTH_OFFSET - 64;
    bytes.copy_within(workbook..workbook + 128, workbook + 128);
    bytes[workbook + 72..workbook + 76].copy_from_slice(&2u32.to_le_bytes());
    let book = &mut bytes[workbook + 128..workbook + 256];
    book[..64].fill(0);
    for (at, unit) in "Book".encode_utf16().enumerate() {
        book[at * 2..at * 2 + 2].copy_from_slice(&unit.to_le_bytes());
    }
    book[64..66].copy_from_slice(&10u16.to_le_bytes());
    bytes[workbook + 116..workbook + 120].copy_from_slice(&0xFFFF_FFF0u32.to_le_bytes());
    let message = convert_bytes(&bytes).unwrap_err().to_string();
    assert!(
        message.contains("its workbook stream chain cannot be followed"),
        "{message}"
    );
}
