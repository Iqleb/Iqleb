use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use rusqlite::Connection;

use super::{
    column_masks, is_interrupted, open, probe, share_sqlite, shared_for, stream_masks, value_error,
    ConversionCancellation, InterruptGuard, BATCH_SIZE,
};

const ROWS: u32 = 300_000;

fn table_of_rows() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big.sqlite");
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(&format!(
        "CREATE TABLE t (a INTEGER, b REAL, c TEXT);
         WITH RECURSIVE n(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM n WHERE x < {ROWS})
         INSERT INTO t SELECT x, x / 3.0, 's' || x FROM n;"
    ))
    .unwrap();
    (dir, path)
}

fn assert_planning(error: &crate::IqlebError) {
    assert_eq!(error.kind(), "cancelled", "{error}");
    assert!(error.fields().contains(&("stage", "planning".to_string())));
}

#[test]
fn a_cancelled_token_aborts_the_type_probe_in_the_planning_stage() {
    let (_dir, path) = table_of_rows();
    let cancellation = ConversionCancellation::new();
    cancellation.cancel();

    let Err(error) = open(&path, None, false, &cancellation) else {
        panic!("a cancelled probe must not return a source");
    };

    assert_planning(&error);
}

fn columns_of(_conn: &Connection) -> Vec<String> {
    ["a", "b", "c"].map(String::from).to_vec()
}

#[test]
fn the_guard_aborts_a_running_statement_at_the_first_progress_call_that_asks() {
    let (_dir, path) = table_of_rows();
    let mut conn = Connection::open(&path).unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&calls);
    let guard = InterruptGuard::install(&mut conn, move || {
        counted.fetch_add(1, Ordering::SeqCst) == 2
    })
    .unwrap();

    let error = column_masks(&guard, "t", &columns_of(&guard), None).unwrap_err();

    assert!(is_interrupted(&error), "{error}");
    assert_eq!(calls.load(Ordering::SeqCst), 3);
    drop(guard);
    let (masks, rows) = column_masks(&conn, "t", &columns_of(&conn), None).unwrap();
    assert_eq!((masks.len(), rows), (3, u64::from(ROWS)));
    assert_eq!(calls.load(Ordering::SeqCst), 3);
}

#[test]
fn the_probe_gives_each_storage_class_its_own_bit() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("CREATE TABLE t (a, b, c); INSERT INTO t VALUES ('x', x'00', 1.5);")
        .unwrap();
    let (masks, _) = column_masks(&conn, "t", &columns_of(&conn), None).unwrap();
    assert_eq!(
        masks.iter().map(|mask| mask.0).collect::<Vec<_>>(),
        [4, 8, 2]
    );
}

#[test]
fn the_guard_removes_its_handler_when_the_probe_unwinds() {
    let (_dir, path) = table_of_rows();
    let mut conn = Connection::open(&path).unwrap();
    let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _guard = InterruptGuard::install(&mut conn, || true).unwrap();
        panic!("probe failed");
    }));
    assert!(unwound.is_err());
    assert!(column_masks(&conn, "t", &columns_of(&conn), None).is_ok());
}

#[test]
fn a_token_cancelled_while_the_probe_runs_is_not_reported_as_a_sqlite_failure() {
    let (_dir, path) = table_of_rows();
    let mut conn = Connection::open(&path).unwrap();
    let cancellation = ConversionCancellation::new();
    let guard = InterruptGuard::on_cancel(&mut conn, &path, &cancellation).unwrap();
    cancellation.cancel();

    let error = column_masks(&guard, "t", &columns_of(&guard), None).unwrap_err();

    let error = value_error(&guard, "t", &path, &cancellation, None, error);
    assert_planning(&error);
}

#[test]
fn an_interrupt_without_a_cancelled_token_is_still_a_read_failure() {
    let (_dir, path) = table_of_rows();
    let mut conn = Connection::open(&path).unwrap();
    let guard = InterruptGuard::install(&mut conn, || true).unwrap();
    let error = column_masks(&guard, "t", &columns_of(&guard), None).unwrap_err();
    let error = value_error(
        &guard,
        "t",
        &path,
        &ConversionCancellation::new(),
        None,
        error,
    );
    assert_eq!(error.kind(), "read-failed");
}

#[test]
fn a_shared_connection_serves_the_next_conversion_after_a_cancelled_probe() {
    let (_dir, path) = table_of_rows();
    let _shared = share_sqlite(std::slice::from_ref(&path));
    let cancelled = ConversionCancellation::new();
    cancelled.cancel();
    assert!(open(&path, None, false, &cancelled).is_err());

    let source = open(&path, None, false, &ConversionCancellation::new()).unwrap();

    let rows: usize = source.batches.map(|batch| batch.unwrap().num_rows()).sum();
    assert_eq!(rows, ROWS as usize);
}

#[test]
fn a_connection_handed_back_carries_no_handler_of_the_finished_conversion() {
    let (_dir, path) = table_of_rows();
    let _shared = share_sqlite(std::slice::from_ref(&path));
    let finished = ConversionCancellation::new();
    let source = open(&path, None, false, &finished).unwrap();
    assert!(source.batches.map(Result::unwrap).count() > 0);
    finished.cancel();

    let conn = shared_for(&path).unwrap().take().unwrap();

    assert!(column_masks(&conn, "t", &columns_of(&conn), None).is_ok());
}

#[test]
fn a_job_with_its_own_token_is_not_stopped_by_a_cancelled_sibling() {
    let (_dir, path) = table_of_rows();
    let _shared = share_sqlite(std::slice::from_ref(&path));
    let sibling = ConversionCancellation::new();
    let own = ConversionCancellation::new();
    sibling.cancel();

    assert!(open(&path, None, false, &sibling).is_err());
    let mut source = open(&path, None, false, &own).unwrap();

    assert!(source.batches.all(|batch| batch.is_ok()));
}

fn wide_table(columns: usize, rows: u32) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wide.sqlite");
    let conn = Connection::open(&path).unwrap();
    let names: Vec<String> = (0..columns).map(|i| format!("c{i}")).collect();
    conn.execute_batch(&format!(
        "CREATE TABLE t ({});
         WITH RECURSIVE n(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM n WHERE x < {rows})
         INSERT INTO t SELECT {} FROM n;",
        names.join(", "),
        vec!["x"; columns].join(", ")
    ))
    .unwrap();
    (dir, path)
}

fn cancelling_after(calls: usize, token: &ConversionCancellation) -> impl FnMut() -> bool + Send {
    let token = token.clone();
    let mut seen = 0;
    move || {
        seen += 1;
        let stop = seen > calls;
        if stop {
            token.cancel();
        }
        stop
    }
}

#[test]
fn a_wide_table_probe_aborted_by_a_token_cancelled_mid_scan_stops_in_planning() {
    let (_dir, path) = wide_table(401, 200);
    let mut conn = Connection::open(&path).unwrap();
    let columns: Vec<String> = (0..401).map(|i| format!("c{i}")).collect();
    let cancellation = ConversionCancellation::new();
    let guard = InterruptGuard::install(&mut conn, cancelling_after(0, &cancellation)).unwrap();

    let error = stream_masks(&guard, "t", &columns, None, &path, &cancellation).unwrap_err();

    assert_planning(&error);
}

#[test]
fn a_wide_table_opens_with_a_live_token_and_stops_with_a_cancelled_one() {
    let (_dir, path) = wide_table(401, 200);
    let source = open(&path, None, false, &ConversionCancellation::new()).unwrap();
    assert_eq!(source.total_rows, Some(200));
    let cancelled = ConversionCancellation::new();
    cancelled.cancel();
    assert!(open(&path, None, false, &cancelled).is_err());
}

#[test]
fn the_bounded_row_count_check_aborted_mid_scan_stops_in_planning() {
    let (_dir, path) = wide_table(1, BATCH_SIZE as u32 + 1);
    let mut conn = Connection::open(&path).unwrap();
    let columns = vec!["c0".to_string()];
    let bound = Some(BATCH_SIZE as u64);
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&calls);
    let counting = InterruptGuard::install(&mut conn, move || {
        counted.fetch_add(1, Ordering::SeqCst);
        false
    })
    .unwrap();
    column_masks(&counting, "t", &columns, bound).unwrap();
    drop(counting);
    let masks_calls = calls.load(Ordering::SeqCst);
    assert!(masks_calls > 0);
    let cancellation = ConversionCancellation::new();
    let guard =
        InterruptGuard::install(&mut conn, cancelling_after(masks_calls, &cancellation)).unwrap();

    let error = probe(&guard, "t", &columns, bound, &path, &cancellation).unwrap_err();

    assert_planning(&error);
}

#[test]
fn a_bounded_open_past_one_batch_stops_when_cancelled_and_otherwise_reports_no_total() {
    let (_dir, path) = wide_table(1, BATCH_SIZE as u32 + 1);
    let source = open(&path, None, true, &ConversionCancellation::new()).unwrap();
    assert_eq!(source.total_rows, None);
    let cancelled = ConversionCancellation::new();
    cancelled.cancel();
    let Err(error) = open(&path, None, true, &cancelled) else {
        panic!("a cancelled bounded probe must not return a source");
    };
    assert_planning(&error);
}
