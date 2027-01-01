use super::support::*;
use super::*;
use crate::worker_fallback::REFUSE_WORKERS;

fn table(path: &Path) {
    let conn = Connection::open(path).unwrap();
    conn.execute_batch(
        "CREATE TABLE t(i INTEGER, r REAL, s TEXT, b BLOB, n);
         WITH RECURSIVE k(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM k WHERE x < 20000)
         INSERT INTO t SELECT x, x / 3.0, 'row ' || x, CAST(x AS BLOB), NULL FROM k;",
    )
    .unwrap();
}

fn batches(path: &Path, refused: bool) -> Vec<arrow::array::RecordBatch> {
    REFUSE_WORKERS.set(refused);
    let source = open(path, None, false, &ConversionCancellation::new());
    REFUSE_WORKERS.set(false);
    source.unwrap().batches.map(Result::unwrap).collect()
}

#[test]
fn a_refused_worker_reads_the_same_batches_on_the_calling_thread() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("refused.sqlite");
    table(&path);
    let threaded = batches(&path, false);
    let inline = batches(&path, true);
    assert!(threaded.len() > 1);
    assert_eq!(inline, threaded);
}

#[test]
fn a_refused_worker_hands_its_shared_connection_to_the_next_table() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("refused-shared.sqlite");
    table(&path);
    let _shared = share_sqlite(std::slice::from_ref(&path));
    batches(&path, true);
    batches(&path, true);
    assert_eq!(connections_opened(&path), 1);
}
