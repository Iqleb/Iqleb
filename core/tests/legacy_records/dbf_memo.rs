use super::support::*;

fn memo_table(version: u8) -> Vec<u8> {
    let fields = [field("ID", b'N', 2, 0), field("NOTE", b'M', 10, 0)];
    let rows = [
        record(0x20, &[right("1", 2), right("1", 10)]),
        record(0x20, &[right("2", 2), pad(b"", 10)]),
        record(0x20, &[right("3", 2), right("2", 10)]),
    ];
    table(version, 0x03, &fields, &rows)
}

fn block(text: &[u8]) -> Vec<u8> {
    let mut block = vec![0xFF, 0xFF, 0x08, 0x00];
    block.extend_from_slice(&((text.len() + 8) as u32).to_le_bytes());
    block.extend_from_slice(text);
    block.resize(64, 0);
    block
}

fn dbt3() -> Vec<u8> {
    let mut bytes = vec![0u8; 512];
    bytes.extend(pad(b"first note\x1a\x1a", 512));
    bytes.extend_from_slice(b"second\r\nnote\x1a\x1a");
    bytes
}

#[test]
fn dbase_iii_memo_blocks_are_read_from_the_dbt_beside_the_table() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "notes.dbf", &memo_table(0x83));
    write(dir.path(), "notes.dbt", &dbt3());
    assert_eq!(
        dbf_csv(&path),
        "ID,NOTE\n1,first note\n2,\n3,\"second\r\nnote\"\n"
    );
}

#[test]
fn dbase_iv_memo_blocks_carry_their_own_length() {
    for version in [0x8B, 0x8E, 0x7B, 0xCB] {
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), "notes.dbf", &memo_table(version));
        let mut memo = vec![0u8; 512];
        memo[20..22].copy_from_slice(&64u16.to_le_bytes());
        memo.truncate(64);
        memo.extend(block(b"alpha"));
        memo.extend(block(b"beta"));
        write(dir.path(), "notes.dbt", &memo);
        assert_eq!(
            dbf_csv(&path),
            "ID,NOTE\n1,alpha\n2,\n3,beta\n",
            "version 0x{version:02X}"
        );
    }
}

#[test]
fn visual_foxpro_memo_blocks_are_read_from_the_fpt() {
    for version in [0x30, 0x31, 0x32, 0xF5] {
        let dir = tempfile::tempdir().unwrap();
        let fields = [field("ID", b'N', 2, 0), field("NOTE", b'M', 4, 0)];
        let rows = [
            record(0x20, &[right("1", 2), 1u32.to_le_bytes().to_vec()]),
            record(0x20, &[right("2", 2), 0u32.to_le_bytes().to_vec()]),
        ];
        let path = write(dir.path(), "fox.dbf", &table(version, 0x03, &fields, &rows));
        let mut memo = vec![0u8; 512];
        memo[6..8].copy_from_slice(&64u16.to_be_bytes());
        memo.truncate(64);
        let mut block = 1u32.to_be_bytes().to_vec();
        block.extend_from_slice(&6u32.to_be_bytes());
        block.extend_from_slice("memoé".as_bytes());
        block.resize(64, 0);
        memo.extend(block);
        write(dir.path(), "fox.fpt", &memo);
        let csv = iqleb_core::CsvOptions {
            encoding: Some(iqleb_core::InputEncoding::Utf8),
            ..Default::default()
        };
        assert_eq!(
            to_csv(&path, &csv).unwrap(),
            "ID,NOTE\n1,memoé\n2,\n",
            "version 0x{version:02X}"
        );
    }
}

#[test]
fn a_missing_memo_sidecar_refuses_naming_the_expected_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "notes.dbf", &memo_table(0x83));
    let message = refusal(&path, &Default::default());
    assert!(message.contains("'notes.dbt'"), "{message}");
}

#[test]
fn a_sidecar_elsewhere_is_never_searched_for() {
    let dir = tempfile::tempdir().unwrap();
    let nested = dir.path().join("memos");
    std::fs::create_dir(&nested).unwrap();
    write(&nested, "notes.dbt", &dbt3());
    let path = write(dir.path(), "notes.dbf", &memo_table(0x83));
    assert!(refusal(&path, &Default::default()).contains("notes.dbt"));
}

#[test]
fn a_memo_block_past_the_end_of_the_sidecar_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "notes.dbf", &memo_table(0x83));
    write(dir.path(), "notes.dbt", &vec![0u8; 600]);
    let message = refusal(&path, &Default::default());
    assert!(message.contains("memo"), "{message}");
}

#[test]
fn a_binary_foxpro_memo_block_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let fields = [field("ID", b'N', 2, 0), field("NOTE", b'M', 4, 0)];
    let rows = [record(0x20, &[right("1", 2), 1u32.to_le_bytes().to_vec()])];
    let path = write(dir.path(), "bin.dbf", &table(0x30, 0x03, &fields, &rows));
    let mut memo = vec![0u8; 64];
    memo[6..8].copy_from_slice(&64u16.to_be_bytes());
    let mut block = 0u32.to_be_bytes().to_vec();
    block.extend_from_slice(&4u32.to_be_bytes());
    block.extend_from_slice(b"\x01\x02\x03\x04");
    block.resize(64, 0);
    memo.extend(block);
    write(dir.path(), "bin.fpt", &memo);
    let message = refusal(&path, &Default::default());
    assert!(message.contains("holds binary data, not text"), "{message}");
}

#[test]
fn a_dbase_iv_block_that_declares_only_its_header_is_an_empty_memo() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "notes.dbf", &memo_table(0x8B));
    let mut memo = vec![0u8; 64];
    memo[20..22].copy_from_slice(&64u16.to_le_bytes());
    memo.extend(block(b""));
    memo.extend(block(b"beta"));
    write(dir.path(), "notes.dbt", &memo);
    assert_eq!(dbf_csv(&path), "ID,NOTE\n1,\n2,\n3,beta\n");
}
