use super::support::*;
use iqleb_core::CsvOptions;

fn refused_type(kind: u8) -> String {
    let dir = tempfile::tempdir().unwrap();
    let fields = [field("A", kind, 4, 0)];
    let rows = [record(0x20, &[pad(b"x", 4)])];
    let path = write(dir.path(), "kind.dbf", &table(0x03, 0x03, &fields, &rows));
    refusal(&path, &CsvOptions::default())
}

#[test]
fn an_unread_field_type_is_named_in_the_refusal() {
    let cases: [(u8, &str); 6] = [
        (b'G', "G (general/OLE)"),
        (b'P', "P (picture)"),
        (b'V', "V (variable-length)"),
        (b'Q', "Q (variable-length)"),
        (b'X', "X"),
        (0x01, "0x01"),
    ];
    for (kind, name) in cases {
        let message = refused_type(kind);
        let expected = format!("has type {name}, which Iqleb does not read");
        assert!(message.contains(&expected), "{message}");
    }
}
