use super::support::*;

const SMALL: usize = 1024;

fn zeros(length: usize) -> Vec<u8> {
    vec![0; length]
}

#[test]
fn a_zlib_stream_that_expands_beyond_its_declared_table_is_damage() {
    let stored = zlib(&zeros(64 << 20));
    assert!(stored.len() < 128 << 10);
    let bytes = woff(&[WoffTable {
        tag: *b"abcd",
        stored,
        original: 128 << 10,
    }]);
    damaged(&bytes, "inflates");
}

#[test]
fn a_zlib_stream_that_expands_less_than_declared_is_damage() {
    let bytes = woff(&[WoffTable {
        tag: *b"abcd",
        stored: zlib(&zeros(SMALL)),
        original: (SMALL * 4) as u32,
    }]);
    damaged(&bytes, "inflates");
}

#[test]
fn a_table_declared_at_the_limit_with_a_tiny_stream_is_damage() {
    let bytes = woff(&[WoffTable {
        tag: *b"abcd",
        stored: zlib(&zeros(SMALL)),
        original: 100 << 20,
    }]);
    damaged(&bytes, "inflates");
}

#[test]
fn a_ratio_of_a_thousand_to_one_is_accepted_when_the_declared_size_is_true() {
    let table = zeros(8 << 20);
    let bytes = woff(&[WoffTable {
        tag: *b"abcd",
        stored: zlib(&table),
        original: table.len() as u32,
    }]);
    assert!(bytes.len() * 500 < table.len());
    assert_eq!(outcome(&bytes), "accepted");
}

#[test]
fn a_brotli_stream_that_expands_beyond_its_declared_size_is_damage() {
    let bytes = woff2(&[arbitrary(SMALL as u32)], &zeros(64 << 20), SMALL as u32);
    assert!(bytes.len() < 128 << 10);
    damaged(&bytes, "decompresses");
}

#[test]
fn a_brotli_stream_that_expands_less_than_declared_is_damage() {
    let bytes = woff2(
        &[arbitrary(SMALL as u32 * 4)],
        &zeros(SMALL),
        SMALL as u32 * 4,
    );
    damaged(&bytes, "decompresses");
}

#[test]
fn a_brotli_stream_declared_at_the_limit_with_a_tiny_stream_is_damage() {
    let bytes = woff2(&[arbitrary(100 << 20)], &zeros(SMALL), 100 << 20);
    damaged(&bytes, "decompresses");
}

#[test]
fn a_brotli_ratio_of_a_thousand_to_one_is_accepted_when_the_declared_size_is_true() {
    let table = zeros(8 << 20);
    let bytes = woff2(&[arbitrary(table.len() as u32)], &table, table.len() as u32);
    assert!(bytes.len() * 500 < table.len());
    assert_eq!(outcome(&bytes), "accepted");
}

#[test]
fn many_tables_that_each_fit_but_together_exceed_the_total_are_refused() {
    let tables: Vec<_> = (0..3)
        .map(|index| Woff2Table {
            flags: ARBITRARY,
            tag: [b'a', b'b', b'c', b'a' + index],
            original: 100 << 20,
            transformed: None,
        })
        .collect();
    assert_eq!(outcome(&woff2(&tables, &[0], 1)), "font-total-bytes");
}

fn empty_tables(count: usize) -> Vec<u8> {
    let tables: Vec<_> = (0..count)
        .map(|index| Woff2Table {
            tag: [b't', (index >> 8) as u8, index as u8, 0],
            ..arbitrary(0)
        })
        .collect();
    woff2(&tables, &[], 0)
}

#[test]
fn the_most_tables_each_declared_empty_are_read_without_error() {
    let bytes = empty_tables(iqleb_core::font::MAX_TABLES);
    assert_ne!(outcome(&bytes), "font-table-count");
}

#[test]
fn one_table_more_than_the_limit_is_refused() {
    let bytes = empty_tables(iqleb_core::font::MAX_TABLES + 1);
    assert_eq!(outcome(&bytes), "font-table-count");
}
