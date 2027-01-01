use super::*;

#[test]
fn finding_the_oversized_column_of_a_wide_table_probes_logarithmically_many_times() {
    const COLUMNS: usize = 1500;
    const BIG: usize = 1200;
    const LAST_ROW: u64 = 19;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wide.sqlite");
    let conn = Connection::open(&path).unwrap();
    let definitions: Vec<String> = (0..COLUMNS).map(|i| format!("c{i}")).collect();
    let values: Vec<String> = (0..COLUMNS)
        .map(|i| {
            if i == BIG {
                format!("CASE WHEN n = {LAST_ROW} THEN zeroblob(2000000) END")
            } else {
                "n".to_string()
            }
        })
        .collect();
    conn.execute_batch(&format!(
        "CREATE TABLE t ({});
         WITH RECURSIVE seq(n) AS (SELECT 0 UNION ALL SELECT n + 1 FROM seq WHERE n < {LAST_ROW})
         INSERT INTO t SELECT {} FROM seq;",
        definitions.join(", "),
        values.join(", ")
    ))
    .unwrap();
    conn.set_limit(Limit::SQLITE_LIMIT_LENGTH, 1_000_000)
        .unwrap();
    REFUSAL_PROBES.with(|probes| probes.set(0));
    let found = oversized_column(
        &conn,
        "t",
        &path,
        &ConversionCancellation::new(),
        Some(LAST_ROW),
    )
    .unwrap();
    assert_eq!(found.as_deref(), Some("c1200"));
    let probes = REFUSAL_PROBES.with(std::cell::Cell::get);
    assert!(probes <= COLUMNS.ilog2() as usize + 2, "{probes}");
}
