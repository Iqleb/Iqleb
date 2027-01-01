use super::support::*;
use super::*;

fn steps_to_convert_every_table(tables: usize) -> usize {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("many.sqlite");
    let names = many_tables(&path, tables);
    let _shared = share_sqlite(std::slice::from_ref(&path));
    CHOICE_STEPS.with(|steps| steps.set(0));
    for name in &names {
        convert_table(&path, name);
    }
    CHOICE_STEPS.with(std::cell::Cell::get)
}

#[test]
fn choosing_each_table_of_a_shared_database_grows_in_step_with_the_tables() {
    let small = steps_to_convert_every_table(20);
    let large = steps_to_convert_every_table(160);
    assert!(small >= 20);
    assert!(large <= 8 * small + 8, "{small} then {large}");
}

fn connections_for_jobs(setup: &str, table: &str, kind: Option<&str>, jobs: usize) -> usize {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("jobs.sqlite");
    Connection::open(&path)
        .unwrap()
        .execute_batch(setup)
        .unwrap();
    let _shared = share_sqlite(std::slice::from_ref(&path));
    let selector = SheetSelector::Name(table.to_string());
    for _ in 0..jobs {
        let opened = open(
            &path,
            Some(&selector),
            false,
            &ConversionCancellation::new(),
        );
        let error = opened.err().unwrap();
        assert!(kind.is_none_or(|kind| error.kind() == kind), "{error}");
    }
    connections_opened(&path)
}

#[test]
fn refused_table_jobs_of_a_shared_database_reuse_their_connection() {
    let setup = "CREATE VIRTUAL TABLE r USING rtree(id, a, b)";
    for jobs in [5, 40] {
        let opened = connections_for_jobs(setup, "r_node", Some("table-not-found"), jobs);
        assert_eq!(opened, 1, "{jobs} jobs");
    }
}

#[test]
fn failing_table_jobs_of_a_shared_database_reuse_their_connection() {
    let setup = "CREATE TABLE t (a INTEGER);
         INSERT INTO t VALUES (-9223372036854775807 - 1);
         ALTER TABLE t ADD COLUMN b AS (abs(a));";
    for jobs in [5, 40] {
        let opened = connections_for_jobs(setup, "t", None, jobs);
        assert_eq!(opened, 1, "{jobs} jobs");
    }
}
