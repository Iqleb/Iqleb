use arrow::csv::ReaderBuilder;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use super::reader::{ByteBoundedReader, BATCH_BYTES};
use super::test_support::string_schema;

const CELLS: usize = 8 * 16_384 * 64;
const NARROW_COLUMNS: usize = 50;
const WIDE_COLUMNS: usize = 8 * 16_384;
const FLOOR_ROWS: usize = 16;

struct Read {
    rows: Vec<usize>,
    decoder_setups: usize,
}

fn read(columns: usize) -> Read {
    let schema = string_schema(columns);
    let row = (0..columns)
        .map(|i| (i % 97).to_string())
        .collect::<Vec<_>>()
        .join(",");
    let input = (0..CELLS / columns)
        .map(|_| row.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let decoder_setups = Arc::new(AtomicUsize::new(0));
    let reader = ByteBoundedReader::new(
        {
            let schema = schema.clone();
            let decoder_setups = decoder_setups.clone();
            move |rows, _| {
                decoder_setups.fetch_add(1, Ordering::Relaxed);
                ReaderBuilder::new(schema.clone())
                    .with_header(false)
                    .with_batch_size(rows)
                    .build_decoder()
            }
        },
        &schema,
        input.as_bytes(),
        BATCH_BYTES,
    );
    let rows = reader.map(|batch| batch.unwrap().num_rows()).collect();
    Read {
        rows,
        decoder_setups: decoder_setups.load(Ordering::Relaxed),
    }
}

#[test]
fn a_narrow_file_is_read_by_one_decoder() {
    let narrow = read(NARROW_COLUMNS);
    assert_eq!(narrow.rows.iter().sum::<usize>(), CELLS / NARROW_COLUMNS);
    assert_eq!(narrow.decoder_setups, 1);
}

#[test]
fn a_wide_file_pays_the_per_column_setup_once_per_floor_of_rows() {
    let wide = read(WIDE_COLUMNS);
    let rows = CELLS / WIDE_COLUMNS;
    assert_eq!(wide.rows.iter().sum::<usize>(), rows);
    assert_eq!(wide.decoder_setups, 2);
    assert!(
        wide.rows.len() <= 1 + rows.div_ceil(FLOOR_ROWS),
        "{} batches for {rows} rows",
        wide.rows.len()
    );
    let (_, grown) = wide.rows.split_first().unwrap();
    let (_, full) = grown.split_last().unwrap();
    assert!(
        full.iter().all(|&batch| batch >= FLOOR_ROWS),
        "{:?}",
        wide.rows
    );
}
