use super::*;

fn counted(rows: &[u64]) -> BlockRows {
    let mut blocks = BlockRows {
        element_bytes: 1,
        ..BlockRows::default()
    };
    for elements in rows {
        blocks.push(0, 1);
        blocks.push(1, elements - 1);
    }
    blocks.end_row();
    blocks
}

fn widest(rows: &[u64], level: usize) -> u64 {
    rows.chunks(1 << level)
        .map(|block| block.iter().sum())
        .max()
        .unwrap()
}

#[test]
fn every_block_size_is_counted() {
    for count in [1, 7, 1000, 8 * 1000, BATCH_SIZE, 2 * BATCH_SIZE + 5] {
        let rows: Vec<u64> = (0..count as u64).map(|n| 1 + n * 7919 % 23).collect();
        let blocks = counted(&rows);
        for level in 0..=TOP {
            assert_eq!(blocks.bytes(level), widest(&rows, level), "{count} {level}");
        }
    }
}

#[test]
fn a_run_of_rows_counts_as_its_rows() {
    for (before, count) in [(0, 1), (3, 40), (5, 3 * BATCH_SIZE as u64 + 9)] {
        let mut rows = vec![4; before];
        rows.extend(vec![1; count as usize]);
        let mut blocks = counted(&rows[..before]);
        blocks.push(0, count);
        blocks.end_row();
        for level in 0..=TOP {
            assert_eq!(
                blocks.bytes(level),
                widest(&rows, level),
                "{before} {count} {level}"
            );
        }
    }
}

#[test]
fn a_batch_holds_the_rows_that_fit() {
    let rows = vec![10; 100];
    let columns = [Some(counted(&rows)), None, Some(counted(&rows))];
    assert_eq!(rows_within(&columns, u64::MAX), Some(BATCH_SIZE));
    assert_eq!(rows_within(&columns, 2 * 10 * 16), Some(16));
    assert_eq!(rows_within(&columns, 1), Some(1));
    assert_eq!(rows_within(&[None], 1), None);
}

#[test]
fn a_page_that_cannot_be_counted_is_one_row() {
    let mut blocks = counted(&[2]);
    blocks.page(&PageLevels {
        stream: None,
        width: 1,
        values: 50,
    });
    blocks.end_row();
    assert_eq!(blocks.bytes(0), 50);
    assert_eq!(blocks.bytes(TOP), 52);
}
