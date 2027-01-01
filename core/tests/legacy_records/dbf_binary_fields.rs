use super::support::*;

const BINARY: u8 = 0x04;

fn csv_of(version: u8, flags: u8, cells: &[&[u8; 4]]) -> String {
    let rows: Vec<Vec<u8>> = cells
        .iter()
        .map(|cell| record(0x20, &[cell.to_vec()]))
        .collect();
    convert_table(&[flagged("KEY", b'C', 4, flags)], &rows, version)
}

#[test]
fn a_binary_character_field_keeps_every_byte() {
    for version in [0x30, 0x31, 0x32] {
        assert_eq!(
            csv_of(
                version,
                BINARY,
                &[
                    &[1, 2, 0, 0],
                    &[1, 2, b' ', b' '],
                    &[0x81, 0x8D, 0xFF, 0],
                    b"    "
                ]
            ),
            "KEY\nbase64:AQIAAA==\nbase64:AQIgIA==\nbase64:gY3/AA==\nbase64:ICAgIA==\n"
        );
    }
}

#[test]
fn a_nullable_binary_field_still_reads_its_null_bit() {
    let fields = [
        flagged("KEY", b'C', 2, BINARY | 0x02),
        flagged("_NullFlags", b'0', 1, 0x05),
    ];
    let rows = [
        record(0x20, &[vec![7, 0], vec![0]]),
        record(0x20, &[vec![7, 0], vec![1]]),
    ];
    assert_eq!(
        convert_table(&fields, &rows, 0x30),
        "KEY\nbase64:BwA=\n\"\"\n"
    );
}

#[test]
fn a_binary_memo_field_keeps_every_byte() {
    let dir = tempfile::tempdir().unwrap();
    let fields = [flagged("RAW", b'M', 4, BINARY), flagged("NOTE", b'M', 4, 0)];
    let row = |raw: u32, note: u32| {
        record(
            0x20,
            &[raw.to_le_bytes().to_vec(), note.to_le_bytes().to_vec()],
        )
    };
    let path = write(
        dir.path(),
        "m.dbf",
        &table(0x30, 0x03, &fields, &[row(1, 2), row(0, 0)]),
    );
    let mut memo = vec![0u8; 64];
    memo[6..8].copy_from_slice(&64u16.to_be_bytes());
    for text in [&[0x81, b' ', 0, b' '][..], b"text"] {
        let mut block = 1u32.to_be_bytes().to_vec();
        block.extend_from_slice(&(text.len() as u32).to_be_bytes());
        block.extend_from_slice(text);
        block.resize(64, 0);
        memo.extend(block);
    }
    write(dir.path(), "m.fpt", &memo);
    assert_eq!(dbf_csv(&path), "RAW,NOTE\nbase64:gSAAIA==,text\n,\n");
}

#[test]
fn the_flag_changes_nothing_outside_a_foxpro_text_field() {
    for (version, flags) in [(0x30, 0), (0x03, BINARY), (0xF5, BINARY)] {
        assert_eq!(csv_of(version, flags, &[b"ab  "]), "KEY\nab\n");
    }
    let fields = [flagged("N", b'I', 4, BINARY)];
    let rows = [record(0x20, &[7u32.to_le_bytes().to_vec()])];
    assert_eq!(convert_table(&fields, &rows, 0x30), "N\n7\n");
}
