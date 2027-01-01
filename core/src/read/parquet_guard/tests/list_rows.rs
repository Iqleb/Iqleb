use super::super::list_rows::{
    check_list_row, list_element_bytes, may_exceed, row_elements_in_chunk_at_most, ListRows,
};
use super::support::uleb;
use std::path::Path;

fn rle(value: u8, count: usize) -> Vec<u8> {
    let mut stream = Vec::new();
    uleb((count << 1) as u64, &mut stream);
    stream.push(value);
    stream
}

fn bit_packed_width_one(bits: &[u8]) -> Vec<u8> {
    let mut stream = vec![(bits.len().div_ceil(8) << 1 | 1) as u8];
    for group in bits.chunks(8) {
        stream.push(
            group
                .iter()
                .enumerate()
                .fold(0, |byte, (i, &b)| byte | b << i),
        );
    }
    stream
}

fn kind(result: Result<(), crate::IqlebError>) -> Option<&'static str> {
    result.err().map(|error| error.kind())
}

#[test]
fn a_row_continuing_over_several_pages_is_counted_whole() {
    let mut rows = ListRows::default();
    assert!(rows.feed(&[rle(0, 1), rle(1, 9)].concat(), 1, 10));
    assert!(rows.feed(&rle(1, 10), 1, 10));
    assert!(rows.feed(&rle(1, 5), 1, 5));
    assert_eq!(rows.widest(), 25);
}

#[test]
fn a_row_start_closes_the_row_before_it() {
    let mut rows = ListRows::default();
    assert!(rows.feed(
        &[rle(0, 1), rle(1, 6), rle(0, 1), rle(1, 2)].concat(),
        1,
        10
    ));
    assert_eq!(rows.widest(), 7);
}

#[test]
fn many_rows_of_one_element_count_one() {
    let mut rows = ListRows::default();
    assert!(rows.feed(&rle(0, 1000), 1, 1000));
    assert_eq!(rows.widest(), 1);
}

#[test]
fn bit_packed_levels_are_counted_like_run_length_levels() {
    let mut rows = ListRows::default();
    let bits = [0, 1, 1, 1, 0, 1, 1, 0];
    assert!(rows.feed(&bit_packed_width_one(&bits), 1, 8));
    assert_eq!(rows.widest(), 4);
}

#[test]
fn a_stream_that_does_not_cover_the_values_is_not_counted() {
    let mut rows = ListRows::default();
    assert!(!rows.feed(&rle(1, 3), 1, 10));
    assert!(!rows.feed(&[0x80], 1, 10));
}

#[test]
fn a_chunk_bound_never_exceeds_its_values_and_drops_one_per_extra_row() {
    assert_eq!(row_elements_in_chunk_at_most(100, 1), 100);
    assert_eq!(row_elements_in_chunk_at_most(100, 100), 1);
    assert_eq!(row_elements_in_chunk_at_most(0, 0), 0);
    assert_eq!(row_elements_in_chunk_at_most(5, 50), 0);
}

#[test]
fn a_row_is_refused_exactly_when_its_charge_passes_the_budget() {
    let path = Path::new("t.parquet");
    let budget = 1000 * list_element_bytes(4);
    assert_eq!(kind(check_list_row(path, 1000, 4, budget)), None);
    assert_eq!(
        kind(check_list_row(path, 1001, 4, budget)),
        Some("needs-memory")
    );
    assert!(!may_exceed(1000, 4, budget));
    assert!(may_exceed(1001, 4, budget));
}

#[test]
fn a_row_with_more_elements_than_a_cell_can_hold_is_refused_at_any_budget() {
    let path = Path::new("t.parquet");
    assert_eq!(
        kind(check_list_row(path, 16 * 1024 * 1024, 4, u64::MAX)),
        Some("needs-memory")
    );
    assert_eq!(kind(check_list_row(path, 1024, 4, u64::MAX)), None);
}

#[test]
fn the_charge_does_not_wrap() {
    assert_eq!(
        kind(check_list_row(
            Path::new("t.parquet"),
            u64::MAX,
            u64::MAX,
            u64::MAX - 1
        )),
        Some("needs-memory")
    );
}
