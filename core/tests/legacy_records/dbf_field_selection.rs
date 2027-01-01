use super::support::*;

#[test]
fn a_system_column_is_left_out() {
    let fields = [
        field("A", b'C', 2, 0),
        flagged("SYS", b'C', 3, 0x01),
        field("B", b'C', 2, 0),
    ];
    let rows = [record(0x20, &[pad(b"a", 2), pad(b"zzz", 3), pad(b"b", 2)])];
    assert_eq!(convert_table(&fields, &rows, 0x30), "A,B\na,b\n");
}

#[test]
fn a_reserved_descriptor_byte_never_hides_a_dbase_column() {
    let fields = [
        field("NAME", b'C', 5, 0),
        flagged("PRICE", b'N', 3, 0x01),
        flagged("QTY", b'N', 2, 0xFF),
    ];
    let rows = [record(
        0x20,
        &[pad(b"apple", 5), right("120", 3), right("3", 2)],
    )];
    for version in [
        0x02, 0x03, 0x43, 0x63, 0x7B, 0x83, 0x8B, 0x8E, 0xCB, 0xF5, 0xFB,
    ] {
        assert_eq!(
            convert_table(&fields, &rows, version),
            "NAME,PRICE,QTY\napple,120,3\n",
            "{version:#04x}"
        );
    }
}

#[test]
fn a_zero_typed_column_of_a_dbase_table_is_refused_by_name() {
    let fields = [field("A", b'C', 2, 0), field("PAD", b'0', 1, 0)];
    let rows = [record(0x20, &[pad(b"a", 2), vec![0]])];
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "t.dbf", &table(0x03, 0x03, &fields, &rows));
    let message = refusal(&path, &Default::default());
    assert!(message.contains("PAD"), "{message}");
}

#[test]
fn a_zero_typed_column_is_left_out_without_the_system_flag() {
    let fields = [field("A", b'C', 2, 0), field("PAD", b'0', 1, 0)];
    let rows = [record(0x20, &[pad(b"a", 2), vec![0]])];
    assert_eq!(convert_table(&fields, &rows, 0x30), "A\na\n");
}

#[test]
fn only_the_column_named_null_flags_carries_null_bits() {
    let fields = [flagged("OPT", b'I', 4, 0x02), flagged("PAD", b'0', 1, 0x05)];
    let rows = [record(0x20, &[9i32.to_le_bytes().to_vec(), vec![1]])];
    assert_eq!(convert_table(&fields, &rows, 0x30), "OPT\n9\n");
}

#[test]
fn a_hidden_text_column_named_null_flags_carries_no_null_bits() {
    let fields = [
        flagged("OPT", b'I', 4, 0x02),
        flagged("_NullFlags", b'C', 1, 0x05),
    ];
    let rows = [record(0x20, &[9i32.to_le_bytes().to_vec(), vec![1]])];
    assert_eq!(convert_table(&fields, &rows, 0x30), "OPT\n9\n");
}

#[test]
fn foxpro_null_flags_ignore_ascii_case_and_preserve_unmarked_zeros_and_empty_text() {
    for name in ["_NULLFLAGS", "_nullflags", "_nUlLfLaGs"] {
        let fields = [
            flagged("COUNT", b'I', 4, 0x02),
            flagged("COST", b'Y', 8, 0x02),
            flagged("NOTE", b'C', 2, 0x02),
            flagged(name, b'0', 1, 0x05),
        ];
        let row = |flags| record(0x20, &[vec![0; 4], vec![0; 8], pad(b"", 2), vec![flags]]);
        let rows = [row(0b111), row(0), row(0b101)];
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), "fox.dbf", &table(0x30, 0x03, &fields, &rows));
        let sample = iqleb_core::inspect(&path, None).unwrap().sample;
        assert_eq!(sample[0], [None, None, None], "{name}");
        assert_eq!(sample[1][2].as_deref(), Some(""), "{name}");
        assert_eq!(
            dbf_csv(&path),
            "COUNT,COST,NOTE\n,,\n0,0.0000,\n,0.0000,\n",
            "{name}"
        );
    }
}

#[test]
fn the_ninth_nullable_column_reads_its_null_bit_from_the_second_flag_byte() {
    let names = ["C1", "C2", "C3", "C4", "C5", "C6", "C7", "C8", "C9"];
    let mut fields: Vec<Field> = names.iter().map(|n| flagged(n, b'I', 4, 0x02)).collect();
    fields.push(flagged("_NullFlags", b'0', 2, 0x05));
    let mut cells: Vec<Vec<u8>> = names.iter().map(|_| 0i32.to_le_bytes().to_vec()).collect();
    cells.push(vec![0x00, 0x01]);
    let rows = [record(0x20, &cells)];
    assert_eq!(
        convert_table(&fields, &rows, 0x30),
        "C1,C2,C3,C4,C5,C6,C7,C8,C9\n0,0,0,0,0,0,0,0,\n"
    );
}

#[test]
fn numeric_and_float_columns_one_byte_wide_read() {
    let fields = [field("N", b'N', 1, 0), field("F", b'F', 1, 0)];
    let rows = [record(0x20, &[b"7".to_vec(), b"5".to_vec()])];
    assert_eq!(convert_table(&fields, &rows, 0x03), "N,F\n7,5.0\n");
}

#[test]
fn a_whole_number_eighteen_digits_wide_is_an_integer() {
    let fields = [field("BIG", b'N', 18, 0)];
    let rows = [record(0x20, &[right("+12345678901234567", 18)])];
    assert_eq!(
        convert_table(&fields, &rows, 0x03),
        "BIG\n12345678901234567\n"
    );
}

#[test]
fn a_table_whose_columns_are_all_system_columns_refuses() {
    let fields = [flagged("SYS", b'C', 3, 0x01)];
    let dir = tempfile::tempdir().unwrap();
    let bytes = table(0x30, 0x03, &fields, &[record(0x20, &[pad(b"abc", 3)])]);
    let path = write(dir.path(), "t.dbf", &bytes);
    let message = refusal(&path, &Default::default());
    assert!(message.contains("no readable fields"), "{message}");
}

#[test]
fn two_columns_with_one_name_refuse() {
    let fields = [field("DUP", b'C', 1, 0), field("DUP", b'C', 1, 0)];
    let dir = tempfile::tempdir().unwrap();
    let bytes = table(
        0x03,
        0x03,
        &fields,
        &[record(0x20, &[b"a".to_vec(), b"b".to_vec()])],
    );
    let path = write(dir.path(), "t.dbf", &bytes);
    let message = refusal(&path, &Default::default());
    assert!(message.contains("DUP"), "{message}");
}
