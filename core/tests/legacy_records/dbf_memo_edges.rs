use super::support::*;

fn table_with_memos(version: u8, width: u8, blocks: &[u32]) -> Vec<u8> {
    let fields = [field("ID", b'N', 2, 0), field("NOTE", b'M', width, 0)];
    let rows: Vec<Vec<u8>> = blocks
        .iter()
        .enumerate()
        .map(|(index, &block)| {
            let reference = if width == 4 {
                block.to_le_bytes().to_vec()
            } else {
                right(&block.to_string(), 10)
            };
            record(0x20, &[right(&(index + 1).to_string(), 2), reference])
        })
        .collect();
    table(version, 0x03, &fields, &rows)
}

#[test]
fn a_dbase_iv_sidecar_with_a_header_of_exactly_22_bytes_still_names_its_block_size() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "n.dbf", &table_with_memos(0x8B, 10, &[1]));
    let mut memo = vec![0u8; 22];
    memo[20..22].copy_from_slice(&64u16.to_le_bytes());
    write(dir.path(), "n.dbt", &memo);
    let message = refusal(&path, &Default::default());
    assert!(message.contains("lies past the end"), "{message}");
}

#[test]
fn a_foxpro_sidecar_with_a_header_of_exactly_8_bytes_still_names_its_block_size() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "n.dbf", &table_with_memos(0x30, 4, &[1]));
    let mut memo = vec![0u8; 8];
    memo[6..8].copy_from_slice(&64u16.to_be_bytes());
    write(dir.path(), "n.fpt", &memo);
    let message = refusal(&path, &Default::default());
    assert!(message.contains("lies past the end"), "{message}");
}

#[test]
fn a_dbase_iii_memo_longer_than_two_blocks_reads_from_a_later_block() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "n.dbf", &table_with_memos(0x83, 10, &[1]));
    let mut memo = vec![0u8; 512];
    memo.extend(vec![b'a'; 1100]);
    memo.push(0x1A);
    write(dir.path(), "n.dbt", &memo);
    assert_eq!(dbf_csv(&path), format!("ID,NOTE\n1,{}\n", "a".repeat(1100)));
}

#[test]
fn a_memo_block_that_starts_at_the_end_of_the_sidecar_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "n.dbf", &table_with_memos(0x83, 10, &[1, 2]));
    let mut memo = vec![0u8; 512];
    memo.extend(pad(b"first\x1a", 512));
    write(dir.path(), "n.dbt", &memo);
    let message = refusal(&path, &Default::default());
    assert!(message.contains("lies past the end"), "{message}");
}

fn dbase_iv_sidecar(blocks: &[Vec<u8>]) -> Vec<u8> {
    let mut memo = vec![0u8; 64];
    memo[20..22].copy_from_slice(&64u16.to_le_bytes());
    for block in blocks {
        memo.extend_from_slice(block);
    }
    memo
}

fn foxpro_sidecar(blocks: &[Vec<u8>]) -> Vec<u8> {
    let mut memo = vec![0u8; 64];
    memo[6..8].copy_from_slice(&64u16.to_be_bytes());
    for block in blocks {
        memo.extend_from_slice(block);
    }
    memo
}

fn dbase_iv_header(declared: u32) -> Vec<u8> {
    let mut block = vec![0xFF, 0xFF, 0x08, 0x00];
    block.extend_from_slice(&declared.to_le_bytes());
    block
}

#[test]
fn a_dbase_iv_block_that_ends_the_sidecar_with_its_header_reads_as_empty() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "n.dbf", &table_with_memos(0x8B, 10, &[1]));
    write(
        dir.path(),
        "n.dbt",
        &dbase_iv_sidecar(&[dbase_iv_header(8)]),
    );
    assert_eq!(dbf_csv(&path), "ID,NOTE\n1,\n");
}

#[test]
fn a_dbase_iv_block_declaring_seven_bytes_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "n.dbf", &table_with_memos(0x8B, 10, &[1]));
    let mut block = dbase_iv_header(7);
    block.resize(64, 0);
    write(dir.path(), "n.dbt", &dbase_iv_sidecar(&[block]));
    let message = refusal(&path, &Default::default());
    assert!(message.contains("declares 7 bytes"), "{message}");
}

#[test]
fn a_foxpro_block_that_ends_the_sidecar_with_its_header_reads_as_empty() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "n.dbf", &table_with_memos(0x30, 4, &[1]));
    let mut block = 1u32.to_be_bytes().to_vec();
    block.extend_from_slice(&0u32.to_be_bytes());
    write(dir.path(), "n.fpt", &foxpro_sidecar(&[block]));
    assert_eq!(dbf_csv(&path), "ID,NOTE\n1,\n");
}

#[test]
fn a_dbase_iv_sidecar_with_a_block_size_of_zero_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "n.dbf", &table_with_memos(0x8B, 10, &[1]));
    write(dir.path(), "n.dbt", &[0u8; 64]);
    let message = refusal(&path, &Default::default());
    assert!(message.contains("block size is 0"), "{message}");
}

#[test]
fn a_foxpro_sidecar_with_a_block_size_of_zero_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "n.dbf", &table_with_memos(0x30, 4, &[1]));
    write(dir.path(), "n.fpt", &[0u8; 64]);
    let message = refusal(&path, &Default::default());
    assert!(message.contains("block size is 0"), "{message}");
}

#[test]
fn a_dbase_iv_block_that_reaches_past_the_end_of_the_sidecar_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "n.dbf", &table_with_memos(0x8B, 10, &[1]));
    let mut block = dbase_iv_header(1000);
    block.resize(64, 0);
    write(dir.path(), "n.dbt", &dbase_iv_sidecar(&[block]));
    let message = refusal(&path, &Default::default());
    assert!(message.contains("reaches past the end"), "{message}");
}

#[test]
fn a_foxpro_block_that_reaches_past_the_end_of_the_sidecar_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "n.dbf", &table_with_memos(0x30, 4, &[1]));
    let mut block = 1u32.to_be_bytes().to_vec();
    block.extend_from_slice(&1000u32.to_be_bytes());
    block.resize(64, 0);
    write(dir.path(), "n.fpt", &foxpro_sidecar(&[block]));
    let message = refusal(&path, &Default::default());
    assert!(message.contains("reaches past the end"), "{message}");
}

#[test]
fn a_dbase_iv_block_without_the_memo_header_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "n.dbf", &table_with_memos(0x8B, 10, &[1]));
    write(dir.path(), "n.dbt", &dbase_iv_sidecar(&[vec![0u8; 64]]));
    let message = refusal(&path, &Default::default());
    assert!(message.contains("has no memo header"), "{message}");
}
