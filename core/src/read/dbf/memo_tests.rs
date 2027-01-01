use std::fs::File;
use std::io::Write;
use std::path::PathBuf;

use super::header::MemoFlavor;
use super::memo::{self, MAX_MEMO_BYTES};
use crate::read::guard::Budget;

const BLOCK: usize = 64;

fn sidecar(flavor: MemoFlavor, size: u64) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let table = dir.path().join("t.dbf");
    let mut file = File::create(dir.path().join(format!("t.{}", flavor.extension()))).unwrap();
    let mut head = vec![0u8; BLOCK];
    let mut block = Vec::new();
    match flavor {
        MemoFlavor::Fpt => {
            head[6..8].copy_from_slice(&(BLOCK as u16).to_be_bytes());
            block.extend_from_slice(&1u32.to_be_bytes());
            block.extend_from_slice(&(size as u32).to_be_bytes());
        }
        _ => {
            head[20..22].copy_from_slice(&(BLOCK as u16).to_le_bytes());
            block.extend_from_slice(&[0xFF, 0xFF, 0x08, 0x00]);
            block.extend_from_slice(&((size + 8) as u32).to_le_bytes());
        }
    }
    file.write_all(&head).unwrap();
    file.write_all(&block).unwrap();
    file.set_len(BLOCK as u64 + 8 + size).unwrap();
    (dir, table)
}

fn read(flavor: MemoFlavor, size: u64, limit: u64) -> Result<(), String> {
    let (_dir, table) = sidecar(flavor, size);
    memo::open(&table, flavor, Budget::new(&table, limit))
        .and_then(|mut memo| memo.read(1).map(|_| ()))
        .map_err(|error| error.to_string())
}

#[test]
fn a_memo_of_exactly_the_limit_reads() {
    for flavor in [MemoFlavor::Fpt, MemoFlavor::Dbt4] {
        assert_eq!(read(flavor, MAX_MEMO_BYTES, 1 << 31), Ok(()), "{flavor:?}");
    }
}

#[test]
fn a_memo_one_byte_past_the_limit_refuses() {
    for flavor in [MemoFlavor::Fpt, MemoFlavor::Dbt4] {
        let error = read(flavor, MAX_MEMO_BYTES + 1, 1 << 31).unwrap_err();
        assert!(error.contains("-byte limit"), "{flavor:?}: {error}");
    }
}

#[test]
fn the_block_header_charge_is_released_before_the_body_is_read() {
    for flavor in [MemoFlavor::Fpt, MemoFlavor::Dbt4] {
        assert_eq!(read(flavor, 1000, 1000), Ok(()), "{flavor:?}");
    }
}

#[test]
fn a_dbase_iii_memo_of_exactly_the_limit_reads() {
    let dir = tempfile::tempdir().unwrap();
    let table = dir.path().join("t.dbf");
    File::create(dir.path().join("t.dbt"))
        .unwrap()
        .set_len(512 + MAX_MEMO_BYTES)
        .unwrap();
    let mut memo = memo::open(&table, MemoFlavor::Dbt3, Budget::new(&table, 1 << 31)).unwrap();
    assert_eq!(memo.read(1).unwrap().len() as u64, MAX_MEMO_BYTES);
}

#[test]
fn a_dbase_iii_memo_without_a_terminator_past_the_limit_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let table = dir.path().join("t.dbf");
    File::create(dir.path().join("t.dbt"))
        .unwrap()
        .set_len(512 + MAX_MEMO_BYTES + 512)
        .unwrap();
    let mut memo = memo::open(&table, MemoFlavor::Dbt3, Budget::new(&table, 1 << 31)).unwrap();
    let error = memo.read(1).err().expect("refuses").to_string();
    assert!(error.contains("a memo is past the"), "{error}");
}
