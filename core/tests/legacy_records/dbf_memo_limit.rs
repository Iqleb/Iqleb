use super::support::*;

const LIMIT: usize = 64 * 1024 * 1024;
const BLOCK: usize = 64;

fn blocks(bytes: usize) -> usize {
    (8 + bytes).div_ceil(BLOCK)
}

fn fpt(memos: &[(usize, u8)]) -> Vec<u8> {
    let mut file = vec![0u8; BLOCK];
    file[6..8].copy_from_slice(&(BLOCK as u16).to_be_bytes());
    for &(size, fill) in memos {
        let mut block = 1u32.to_be_bytes().to_vec();
        block.extend_from_slice(&(size as u32).to_be_bytes());
        block.resize(8 + size, fill);
        block.resize(blocks(size) * BLOCK, 0);
        file.extend(block);
    }
    file
}

fn table_of(sizes: &[usize]) -> Vec<u8> {
    let fields = [field("ID", b'N', 2, 0), field("NOTE", b'M', 4, 0)];
    let mut next = 1u32;
    let rows: Vec<Vec<u8>> = sizes
        .iter()
        .enumerate()
        .map(|(index, &size)| {
            let row = record(
                0x20,
                &[
                    right(&(index + 1).to_string(), 2),
                    next.to_le_bytes().to_vec(),
                ],
            );
            next += blocks(size) as u32;
            row
        })
        .collect();
    table(0x30, 0x03, &fields, &rows)
}

#[test]
fn a_memo_one_byte_past_the_limit_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "over.dbf", &table_of(&[LIMIT + 1]));
    write(dir.path(), "over.fpt", &fpt(&[(LIMIT + 1, b'a')]));
    let message = refusal(&path, &Default::default());
    assert!(message.contains("limit"), "{message}");
}

#[test]
fn records_after_a_batch_cut_short_by_large_memos_still_read() {
    let dir = tempfile::tempdir().unwrap();
    let half = LIMIT * 5 / 8;
    let path = write(dir.path(), "cut.dbf", &table_of(&[half, half, 5, 6]));
    write(
        dir.path(),
        "cut.fpt",
        &fpt(&[(half, b'a'), (half, b'b'), (5, b'c'), (6, b'd')]),
    );
    let csv = dbf_csv(&path);
    assert_eq!(
        csv.len(),
        "ID,NOTE\n".len() + 2 * (3 + half) + 2 * 3 + 5 + 6
    );
    assert!(csv.ends_with("\n3,ccccc\n4,dddddd\n"));
}
