use super::support::*;
use super::*;

#[test]
fn decode_batch_rows_is_monotone_and_clamped() {
    let rows = |n: usize| decode_batch_rows(&schema_of(n, DataType::Utf8));
    assert_eq!(rows(0), crate::read::BATCH_SIZE);
    assert_eq!(rows(1), crate::read::BATCH_SIZE);
    assert_eq!(rows(10_001), 5);
    assert_eq!(rows(16_385), 1);
    assert_eq!(rows(10_000_000), 1);
    let mut previous = rows(1);
    for n in [2, 16, 100, 1_000, 4_000, 10_001, 70_001] {
        let current = rows(n);
        assert!((1..=previous).contains(&current));
        previous = current;
    }
}

#[test]
fn sequential_batch_rows_keeps_a_floor_of_cells_per_batch() {
    let rows = |n: usize| sequential_batch_rows(&schema_of(n, DataType::Utf8));
    assert_eq!(rows(1), crate::read::BATCH_SIZE);
    assert_eq!(rows(100), 1_302);
    assert_eq!(rows(5_000), 18);
    assert_eq!(rows(10_000), 104);
    assert_eq!(rows(16_000), 65);
    assert_eq!(rows(65_536), 16);
    assert_eq!(rows(131_072), 16);
    assert_eq!(rows(10_000_000), 16);
}

#[test]
fn a_chunk_is_planned_only_while_it_holds_the_floor_of_rows() {
    assert!(chunks_hold_floor_rows(0));
    assert!(chunks_hold_floor_rows(1));
    assert!(chunks_hold_floor_rows(16_384));
    assert!(!chunks_hold_floor_rows(16_385));
    assert!(!chunks_hold_floor_rows(131_072));
}

#[test]
fn a_chunk_is_planned_only_while_its_worst_case_decode_fits_the_limit() {
    use arrow::datatypes::{Field, Schema};
    let fits = |n: usize, data_type: DataType| chunks_decode_within_limit(&schema_of(n, data_type));
    assert!(fits(1, DataType::Utf8));
    assert!(fits(2_000, DataType::Utf8));
    assert!(fits(2_548, DataType::Utf8));
    assert!(!fits(2_549, DataType::Utf8));
    assert!(!fits(4_096, DataType::Utf8));
    assert!(!fits(8_192, DataType::Utf8));
    assert!(!fits(16_384, DataType::Utf8));
    assert!(fits(16_384, DataType::Int64));
    assert!(fits(131_072, DataType::Int64));
    let mixed = |text: usize, numbers: usize| {
        let fields: Vec<Field> = (0..text)
            .map(|i| Field::new(format!("t{i}"), DataType::Utf8, true))
            .chain((0..numbers).map(|i| Field::new(format!("n{i}"), DataType::Int64, true)))
            .collect();
        chunks_decode_within_limit(&Schema::new(fields))
    };
    assert!(mixed(2_400, 0));
    assert!(!mixed(2_400, 1_600));
    assert!(mixed(2_408, 1_468));
}
