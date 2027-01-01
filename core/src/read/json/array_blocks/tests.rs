use super::*;

fn limits_of(record: &str, records: usize) -> BlockLimits {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.json");
    std::fs::write(&path, format!("[{}]", vec![record; records].join(",\n"))).unwrap();
    let cancellation = ConversionCancellation::default();
    let found = ArrayBlocks::discover(&path, 4, &mut |_| {}, &cancellation).unwrap();
    found.unwrap().limits
}

#[test]
fn plain_records_suit_split_blocks() {
    let limits = limits_of(r#"{"id":1,"name":"a name of a few words"}"#, 100_000);
    assert!(limits.least_rows.unwrap() > 1000);
    assert!(limits.most_bytes >= SCHEMA_BLOCK_BYTES);
    assert!(limits.suit(2 * 16));
}

#[test]
fn many_short_records_do_not_suit_a_wide_schema() {
    let limits = limits_of("{}", 1_000_000);
    assert!(limits.suit(16));
    assert!(!limits.suit(500 * 16));
}

#[test]
fn records_that_fill_a_batch_by_bytes_do_not_suit_split_blocks() {
    let long = format!(r#"{{"text":"{}"}}"#, "x".repeat(4000));
    assert!(!limits_of(&long, 1000).suit(16));
    assert!(limits_of(&long, 100).suit(16));
}
