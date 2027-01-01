use super::super::protocol::{is_truncated, skip_value, SliceProtocol, MAX_SKIP_DEPTH};

const NAMES: [&str; 13] = [
    "Stop", "Bool", "Bool", "I08", "I16", "I32", "I64", "Double", "String", "List", "Set", "Map",
    "Struct",
];

fn field_type(byte: u8) -> Result<String, String> {
    SliceProtocol::new(&[0x10 | byte])
        .read_field_begin()
        .map(|(wire, _)| format!("{wire:?}"))
        .map_err(|e| e.to_string())
}

fn element_type(byte: u8) -> Result<String, String> {
    SliceProtocol::new(&[0x10 | byte])
        .read_list_set_begin()
        .map(|(wire, _)| format!("{wire:?}"))
        .map_err(|e| e.to_string())
}

fn skip_first_field(bytes: &[u8], depth: u8) -> (String, bool) {
    let mut protocol = SliceProtocol::new(bytes);
    let (wire, _) = protocol.read_field_begin().unwrap();
    let err = skip_value(&mut protocol, wire, depth).unwrap_err();
    (err.to_string(), is_truncated(&err))
}

#[test]
fn field_type_bytes_map_to_the_compact_wire_types() {
    for (byte, name) in (0u8..).zip(NAMES) {
        assert_eq!(field_type(byte), Ok(name.to_string()), "{byte:#04x}");
    }
    for byte in 0x0D..=0x0F {
        assert_eq!(field_type(byte), Err("bad data".to_string()), "{byte:#04x}");
    }
}

#[test]
fn element_type_bytes_map_to_the_compact_wire_types() {
    for (byte, name) in (0u8..).zip(NAMES) {
        assert_eq!(element_type(byte), Ok(name.to_string()), "{byte:#04x}");
    }
    for byte in 0x0D..=0x0F {
        assert_eq!(
            element_type(byte),
            Err("bad data".to_string()),
            "{byte:#04x}"
        );
    }
}

#[test]
fn a_rejected_type_byte_reads_bad_data_and_is_not_truncation() {
    let err = SliceProtocol::new(&[0x1D]).read_field_begin().unwrap_err();
    assert_eq!(err.to_string(), "bad data");
    assert!(!is_truncated(&err));
}

#[test]
fn running_out_of_bytes_reads_end_of_file_and_is_truncation() {
    let err = SliceProtocol::new(&[]).read_field_begin().unwrap_err();
    assert_eq!(err.to_string(), "end of file");
    assert!(is_truncated(&err));
    for bytes in [&[0x15, 0x80][..], &[0x17, 1, 2, 3], &[0x18, 0x05, 1]] {
        assert_eq!(
            skip_first_field(bytes, MAX_SKIP_DEPTH),
            ("end of file".to_string(), true),
            "{bytes:02x?}"
        );
    }
}

#[test]
fn an_overlong_varint_reads_bad_data_and_is_not_truncation() {
    let mut bytes = vec![0x15];
    bytes.extend([0xFF; 10]);
    assert_eq!(
        skip_first_field(&bytes, MAX_SKIP_DEPTH),
        ("bad data".to_string(), false)
    );
}

#[test]
fn exhausted_skip_depth_reads_maximum_skip_depth_reached() {
    assert_eq!(
        skip_first_field(&[0x1C], 0),
        ("maximum skip depth reached".to_string(), false)
    );
}

#[test]
fn sets_and_maps_read_not_implemented() {
    for byte in [0x1A, 0x1B] {
        assert_eq!(
            skip_first_field(&[byte], MAX_SKIP_DEPTH),
            ("not implemented".to_string(), false),
            "{byte:#04x}"
        );
    }
}

#[test]
fn a_list_of_stop_elements_reads_protocol_error() {
    assert_eq!(
        skip_first_field(&[0x19, 0x10], MAX_SKIP_DEPTH),
        ("protocol error".to_string(), false)
    );
}
