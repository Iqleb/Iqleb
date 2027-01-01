use super::support::*;
use super::*;

#[test]
fn a_corruption_deep_in_a_large_table_is_located_to_a_row_range() {
    for to in TARGETS {
        let message = run(to, 40_000, next_id_at(31_999)).unwrap_err();
        assert!(message.contains("column 'id'"), "{message}");
        assert!(
            message.contains("differs within rows 31985 to 32000"),
            "{message}"
        );
    }
}

#[test]
fn a_corruption_in_a_late_partial_chunk_is_located() {
    for to in TARGETS {
        let message = run(to, 40_005, next_id_at(40_004)).unwrap_err();
        assert!(
            message.contains("differs within rows 40001 to 40005"),
            "{message}"
        );
    }
}

#[test]
fn a_corruption_in_a_one_row_partial_chunk_is_located() {
    for to in TARGETS {
        let message = run(to, 40_001, next_id_at(40_000)).unwrap_err();
        assert!(message.contains("differs in row 40001"), "{message}");
    }
}

#[test]
fn rows_swapped_inside_one_chunk_of_a_large_table_are_caught() {
    for to in TARGETS {
        let message = run(to, 40_000, |batch| {
            let mut order: Vec<i64> = (0..40_000).collect();
            order.swap(1_000, 1_001);
            let order = Int64Array::from(order);
            let columns: Vec<ArrayRef> = batch
                .columns()
                .iter()
                .map(|c| arrow::compute::take(c, &order, None).unwrap())
                .collect();
            RecordBatch::try_new(batch.schema(), columns).unwrap()
        })
        .unwrap_err();
        assert!(
            message.contains("differs within rows 993 to 1008"),
            "{message}"
        );
    }
}
