use super::*;
use rusqlite::hooks::{AuthContext, Authorization};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

fn database(dir: &Path, name: &str, tables: usize, views: usize, width: usize) -> PathBuf {
    let path = dir.join(name);
    let conn = Connection::open(&path).unwrap();
    let columns: Vec<String> = (0..width).map(|i| format!("c{i}")).collect();
    conn.execute_batch(&format!("CREATE TABLE t ({})", columns.join(", ")))
        .unwrap();
    conn.execute_batch("BEGIN").unwrap();
    for i in 0..tables {
        conn.execute_batch(&format!("CREATE VIRTUAL TABLE docs{i} USING fts5(body)"))
            .unwrap();
    }
    for i in 0..views {
        let source = if i == 0 {
            "t".to_string()
        } else {
            format!("v{}", i - 1)
        };
        conn.execute_batch(&format!("CREATE VIEW v{i} AS SELECT * FROM {source}"))
            .unwrap();
    }
    conn.execute_batch("COMMIT").unwrap();
    path
}

fn authorizations_while_listing(path: &Path) -> usize {
    let mut conn = connect(path).unwrap();
    let count = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&count);
    conn.authorizer(Some(move |_: AuthContext<'_>| {
        seen.fetch_add(1, Ordering::Relaxed);
        Authorization::Allow
    }))
    .unwrap();
    tables(&mut conn, path).unwrap();
    let total = count.load(Ordering::Relaxed);
    assert!(total > 0);
    total
}

#[test]
fn listing_with_a_virtual_table_does_no_work_per_view_column() {
    let dir = tempfile::tempdir().unwrap();
    let narrow = database(dir.path(), "narrow.sqlite", 1, 40, 2);
    let wide = database(dir.path(), "wide.sqlite", 1, 40, 400);
    assert_eq!(
        authorizations_while_listing(&wide),
        authorizations_while_listing(&narrow)
    );
}

#[test]
fn listing_work_does_not_grow_with_views_next_to_a_virtual_table() {
    let dir = tempfile::tempdir().unwrap();
    let few = database(dir.path(), "few.sqlite", 1, 375, 50);
    let many = database(dir.path(), "many.sqlite", 1, 3_000, 50);
    assert_eq!(
        authorizations_while_listing(&many),
        authorizations_while_listing(&few)
    );
}

#[test]
fn listing_work_is_linear_in_virtual_tables() {
    let dir = tempfile::tempdir().unwrap();
    let few = authorizations_while_listing(&database(dir.path(), "few.sqlite", 25, 0, 2));
    let many = authorizations_while_listing(&database(dir.path(), "many.sqlite", 200, 0, 2));
    assert!(many <= few * 8 + 8, "{few} then {many}");
}

#[test]
fn the_budget_handler_is_gone_once_the_listing_is_done() {
    let dir = tempfile::tempdir().unwrap();
    let path = database(dir.path(), "handler.sqlite", 1, 0, 2);
    let mut conn = connect(&path).unwrap();
    tables(&mut conn, &path).unwrap();
    let counted: i64 = conn
        .query_row(
            "WITH RECURSIVE r(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM r WHERE n < 2000000) \
             SELECT count(*) FROM r",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(counted, 2_000_000);
}

#[test]
fn listing_work_does_not_grow_with_views_alone() {
    let dir = tempfile::tempdir().unwrap();
    let few = database(dir.path(), "few.sqlite", 0, 375, 2);
    let many = database(dir.path(), "many.sqlite", 0, 3_000, 2);
    assert_eq!(
        authorizations_while_listing(&many),
        authorizations_while_listing(&few)
    );
}

#[test]
fn a_schema_load_past_the_time_budget_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = database(dir.path(), "budget.sqlite", 200, 0, 2);
    let mut conn = connect(&path).unwrap();
    let error = tables_within(&mut conn, &path, Duration::ZERO)
        .err()
        .unwrap();
    assert!(
        error.to_string().contains("takes more than 0 seconds"),
        "{error}"
    );
}

#[test]
fn a_schema_load_within_the_time_budget_lists() {
    let dir = tempfile::tempdir().unwrap();
    let path = database(dir.path(), "budget.sqlite", 200, 0, 2);
    let mut conn = connect(&path).unwrap();
    let listed = tables_within(&mut conn, &path, Duration::from_secs(3_600)).unwrap();
    assert_eq!(listed.available.len(), 201);
}
