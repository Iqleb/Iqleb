use super::*;
use crate::read::guard::Charge;
use crate::test_support::Xorshift;

const ROWS: u64 = 2_000;
const ROOMY: u64 = 1 << 32;

fn sqlite_family(path: &Path, seed: u64, rows: u64, width: u64) {
    let mut family = Xorshift(seed);
    let mut conn = Connection::open(path).unwrap();
    conn.execute_batch("CREATE TABLE t (id INTEGER, note TEXT, data BLOB, mixed)")
        .unwrap();
    let transaction = conn.transaction().unwrap();
    for id in 0..rows {
        let note = format!("{:016x}", family.next()).repeat((family.next() % width) as usize);
        let mixed = if id % 2 == 0 {
            ValueRef::Text(note.as_bytes())
        } else {
            ValueRef::Blob(note.as_bytes())
        };
        transaction
            .execute(
                "INSERT INTO t VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![id as i64, note, note.as_bytes(), mixed],
            )
            .unwrap();
    }
    transaction.commit().unwrap();
}

fn charged_rows(rows: u64) -> u64 {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rows.sqlite");
    sqlite_family(&path, 7, rows, 256);
    let mut total = 0;
    pump_family(&path, ROOMY, &ConversionCancellation::new(), &mut |held| {
        total += held.iter().map(Charge::bytes).sum::<u64>()
    })
    .unwrap();
    total
}

fn pump_family(
    path: &Path,
    limit: u64,
    cancellation: &ConversionCancellation,
    keep: &mut dyn FnMut(Vec<Charge>),
) -> Result<(), IqlebError> {
    let budget = Budget::new(path, limit);
    let source = opened(path, &Budget::new(path, ROOMY));
    pump(
        &Connection::open(path).unwrap(),
        Scan {
            table: "t",
            bound: None,
        },
        &source.schema,
        &[
            ClassMask(ClassMask::INTEGER),
            ClassMask(ClassMask::TEXT),
            ClassMask(ClassMask::BLOB),
            ClassMask(ClassMask::TEXT | ClassMask::BLOB),
        ],
        &mut |_, held| {
            keep(held);
            Ok(true)
        },
        &budget,
        cancellation,
    )
}

fn opened(path: &Path, budget: &Budget) -> BatchSource {
    open_within(
        path,
        None,
        false,
        &ConversionCancellation::new(),
        budget.clone(),
    )
    .unwrap()
}

#[test]
fn seeded_sqlite_family_charges_the_batches_it_holds() {
    let dir = tempfile::tempdir().unwrap();
    for rows in [ROWS, ROWS * 8] {
        let path = dir.path().join(format!("{rows}.sqlite"));
        sqlite_family(&path, 7, rows, 256);
        let budget = Budget::new(&path, ROOMY);
        let mut source = opened(&path, &budget);
        let mut read = 0;
        for batch in &mut source.batches {
            let batch = batch.unwrap();
            read += batch.num_rows() as u64;
            assert!(budget.used() >= batch.get_array_memory_size() as u64);
        }
        assert_eq!((read, budget.used()), (rows, 0));
    }
}

#[test]
fn a_wide_table_charges_the_buffers_of_its_columns() {
    for (kind, value) in [("TEXT", "'a'"), ("INTEGER", "1")] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wide.sqlite");
        let columns: Vec<String> = (0..1500).map(|i| format!("c{i} {kind}")).collect();
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(&format!("CREATE TABLE t ({})", columns.join(", ")))
            .unwrap();
        let row = vec![value; 1500].join(", ");
        for _ in 0..40 {
            conn.execute(&format!("INSERT INTO t VALUES ({row})"), [])
                .unwrap();
        }
        let budget = Budget::new(&path, 1 << 20);
        let mut read = 0;
        for batch in opened(&path, &budget).batches {
            let batch = batch.unwrap();
            read += batch.num_rows();
            let held = batch.get_array_memory_size() as u64;
            assert!(held <= budget.limit(), "{kind}: {held}");
            assert!(held <= budget.used(), "{kind}: {held}");
        }
        assert_eq!(read, 40);
    }
}

#[test]
fn a_row_past_the_memory_budget_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("row.sqlite");
    sqlite_family(&path, 11, 8, 64 * 1024);
    let budget = Budget::new(&path, 1 << 20);
    let error = opened(&path, &budget)
        .batches
        .find_map(Result::err)
        .expect("a refusal");
    assert_eq!(error.kind(), "needs-memory");
    assert!(error.to_string().contains("SQLite rows"), "{error}");
}

#[test]
fn a_table_larger_than_the_memory_budget_still_converts_whole() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("whole.sqlite");
    sqlite_family(&path, 13, ROWS * 4, 256);
    let read = |limit| {
        let budget = Budget::new(&path, limit);
        let batches: Vec<_> = opened(&path, &budget).batches.map(Result::unwrap).collect();
        arrow::compute::concat_batches(&batches[0].schema(), &batches).unwrap()
    };
    assert_eq!(read(4 << 20), read(ROOMY));
}

#[test]
fn seeded_sqlite_family_charge_grows_with_its_rows() {
    let (once, eightfold) = (charged_rows(ROWS), charged_rows(ROWS * 8));
    assert!(eightfold > once * 7 && eightfold < once * 9);
}

#[test]
fn a_row_that_fits_alone_is_read_after_rows_that_fill_the_budget() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("alone.sqlite");
    sqlite_family(&path, 11, 8, 256);
    let conn = Connection::open(&path).unwrap();
    for length in [30_000, 90_000, 30_000] {
        conn.execute(
            "INSERT INTO t (note, data) VALUES (hex(zeroblob(?1)), zeroblob(?1))",
            [length],
        )
        .unwrap();
    }
    let budget = Budget::new(&path, 1 << 20);
    let rows: usize = opened(&path, &budget)
        .batches
        .map(|batch| batch.unwrap().num_rows())
        .sum();
    assert_eq!(rows, 11);
}

#[test]
fn a_pump_that_waits_for_memory_can_be_cancelled() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cancelled.sqlite");
    sqlite_family(&path, 17, ROWS, 256);
    let cancellation = ConversionCancellation::new();
    let canceller = cancellation.clone();
    let mut held = Vec::new();
    let mut started = false;
    let error = pump_family(&path, 1 << 20, &cancellation, &mut |charges| {
        held.push(charges);
        if !std::mem::replace(&mut started, true) {
            let canceller = canceller.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(500));
                canceller.cancel();
            });
        }
    })
    .unwrap_err();
    assert_eq!(error.kind(), "cancelled");
}

#[test]
fn a_reader_that_waits_for_memory_ends_when_its_batches_are_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dropped.sqlite");
    sqlite_family(&path, 19, ROWS, 256);
    let budget = Budget::new(&path, 1 << 20);
    let mut source = opened(&path, &budget);
    source.batches.next().unwrap().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(50));
    drop(source);
    assert_eq!(budget.used(), 0);
}
