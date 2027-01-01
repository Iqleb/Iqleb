use super::memo::MAX_MEMO_BYTES;
use super::open_with;
use crate::format::CsvOptions;
use crate::read::guard::Budget;

fn one_field_table(
    dir: &std::path::Path,
    file: &str,
    version: u8,
    kind: u8,
    decimals: u8,
    rows: &[Vec<u8>],
) -> std::path::PathBuf {
    let width = rows[0].len() as u8;
    let mut bytes = vec![0u8; 32];
    bytes[0] = version;
    bytes[4..8].copy_from_slice(&(rows.len() as u32).to_le_bytes());
    bytes[8..10].copy_from_slice(&65u16.to_le_bytes());
    bytes[10..12].copy_from_slice(&(u16::from(width) + 1).to_le_bytes());
    bytes[29] = 0x03;
    let mut descriptor = [0u8; 32];
    descriptor[..2].copy_from_slice(b"ID");
    descriptor[11] = kind;
    descriptor[16] = width;
    descriptor[17] = decimals;
    bytes.extend_from_slice(&descriptor);
    bytes.push(0x0D);
    for row in rows {
        bytes.push(b' ');
        bytes.extend_from_slice(row);
    }
    bytes.push(0x1A);
    let path = dir.join(file);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn four_records(dir: &std::path::Path) -> std::path::PathBuf {
    let rows: Vec<_> = (1..=4).map(|id| format!("{id:>3}").into_bytes()).collect();
    one_field_table(dir, "four.dbf", 0x03, b'N', 0, &rows)
}

#[test]
fn a_batch_the_budget_refuses_ends_the_stream() {
    let dir = tempfile::tempdir().unwrap();
    let path = four_records(dir.path());
    let mut source = open_with(&path, &CsvOptions::default(), Budget::new(&path, 60)).unwrap();
    assert!(matches!(source.batches.next(), Some(Err(_))));
    assert!(source.batches.next().is_none());
}

#[test]
fn a_batch_within_the_budget_reads_and_then_the_stream_ends() {
    let dir = tempfile::tempdir().unwrap();
    let path = four_records(dir.path());
    let mut source = open_with(&path, &CsvOptions::default(), Budget::new(&path, 1 << 20)).unwrap();
    assert_eq!(source.batches.next().unwrap().unwrap().num_rows(), 4);
    assert!(source.batches.next().is_none());
}

#[test]
fn a_file_cut_inside_the_records_refuses_once_and_ends_the_stream() {
    let dir = tempfile::tempdir().unwrap();
    let path = four_records(dir.path());
    let mut source = open_with(&path, &CsvOptions::default(), Budget::new(&path, 1 << 20)).unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_len(40)
        .unwrap();
    let error = source.batches.next().unwrap().unwrap_err().to_string();
    assert!(error.contains("it ends inside the records"), "{error}");
    assert!(source.batches.next().is_none());
}

#[test]
fn a_bad_cell_ends_the_stream() {
    let dir = tempfile::tempdir().unwrap();
    let path = four_records(dir.path());
    let mut bytes = std::fs::read(&path).unwrap();
    bytes[66] = b'x';
    std::fs::write(&path, bytes).unwrap();
    let mut source = open_with(&path, &CsvOptions::default(), Budget::new(&path, 1 << 20)).unwrap();
    assert!(matches!(source.batches.next(), Some(Err(_))));
    assert!(source.batches.next().is_none());
}

#[test]
fn a_scientific_cell_is_charged_for_the_digits_it_expands_to() {
    let dir = tempfile::tempdir().unwrap();
    let rows = vec![b"1E308".to_vec(); 100];
    let path = one_field_table(dir.path(), "four.dbf", 0x03, b'N', 2, &rows);
    let batch = |limit| {
        open_with(&path, &CsvOptions::default(), Budget::new(&path, limit))
            .unwrap()
            .batches
            .next()
            .unwrap()
    };
    assert!(matches!(
        batch(10_000),
        Err(crate::IqlebError::NeedsMemory { .. })
    ));
    assert_eq!(batch(1 << 20).unwrap().num_rows(), 100);
}

fn memo_table(dir: &std::path::Path, blocks: &[u32]) -> std::path::PathBuf {
    let rows: Vec<_> = blocks
        .iter()
        .map(|block| block.to_le_bytes().to_vec())
        .collect();
    one_field_table(dir, "memo.dbf", 0x30, b'M', 0, &rows)
}

#[test]
fn a_memo_of_exactly_the_limit_does_not_cut_the_batch() {
    let dir = tempfile::tempdir().unwrap();
    let path = memo_table(dir.path(), &[1, 0, 0]);
    let mut head = vec![0u8; 64];
    head[6..8].copy_from_slice(&64u16.to_be_bytes());
    head.extend_from_slice(&1u32.to_be_bytes());
    head.extend_from_slice(&(MAX_MEMO_BYTES as u32).to_be_bytes());
    let mut memo = std::fs::File::create(dir.path().join("memo.fpt")).unwrap();
    std::io::Write::write_all(&mut memo, &head).unwrap();
    memo.set_len(72 + MAX_MEMO_BYTES).unwrap();
    let mut source = open_with(&path, &CsvOptions::default(), Budget::new(&path, 1 << 31)).unwrap();
    assert_eq!(source.batches.next().unwrap().unwrap().num_rows(), 3);
}

#[test]
fn memos_past_the_limit_cut_the_batch_after_the_row_that_passed_it() {
    let dir = tempfile::tempdir().unwrap();
    let half = (MAX_MEMO_BYTES * 5 / 8) as u32;
    let blocks = [1, 1 + (8 + half).div_ceil(64), 0, 0];
    let path = memo_table(dir.path(), &blocks);
    let mut memo = vec![0u8; 64];
    memo[6..8].copy_from_slice(&64u16.to_be_bytes());
    for _ in 0..2 {
        let mut block = 1u32.to_be_bytes().to_vec();
        block.extend_from_slice(&half.to_be_bytes());
        block.resize(((8 + half).div_ceil(64) * 64) as usize, 0);
        memo.extend(block);
    }
    std::fs::write(dir.path().join("memo.fpt"), memo).unwrap();
    let mut source = open_with(&path, &CsvOptions::default(), Budget::new(&path, 1 << 31)).unwrap();
    assert_eq!(source.batches.next().unwrap().unwrap().num_rows(), 2);
    assert_eq!(source.batches.next().unwrap().unwrap().num_rows(), 2);
}
