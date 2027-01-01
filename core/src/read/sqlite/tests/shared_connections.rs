use super::support::*;
use super::*;

#[test]
fn finished_table_jobs_hand_their_connection_to_the_next() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("reuse.sqlite");
    let names = many_tables(&path, 40);
    let _shared = share_sqlite(std::slice::from_ref(&path));
    for name in &names {
        convert_table(&path, name);
    }
    assert_eq!(connections_opened(&path), 1);
}

#[test]
fn concurrent_table_jobs_open_no_more_connections_than_workers() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("workers.sqlite");
    let names = many_tables(&path, 40);
    let _shared = share_sqlite(std::slice::from_ref(&path));
    std::thread::scope(|scope| {
        for chunk in names.chunks(10) {
            let path = &path;
            scope.spawn(move || chunk.iter().for_each(|name| convert_table(path, name)));
        }
    });
    assert!(connections_opened(&path) <= 4);
    assert_eq!(schema_listings(&path), 1);
}

fn layers(path: &Path, count: usize) -> Vec<String> {
    let names = many_tables(path, count);
    let conn = Connection::open(path).unwrap();
    conn.execute_batch(
        "CREATE TABLE gpkg_contents(table_name TEXT, data_type TEXT);
         CREATE TABLE gpkg_geometry_columns(table_name TEXT, column_name TEXT, srs_id INTEGER);",
    )
    .unwrap();
    for name in &names {
        conn.execute_batch(&format!(
            "INSERT INTO gpkg_contents VALUES ('{name}', 'features');
             INSERT INTO gpkg_geometry_columns VALUES ('{name}', 'x', 0);
             UPDATE {name} SET x = NULL;"
        ))
        .unwrap();
    }
    names
}

#[test]
fn layer_jobs_of_a_shared_geopackage_reuse_one_connection() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("layers.gpkg");
    let names = layers(&path, 40);
    let _shared = share_sqlite(std::slice::from_ref(&path));
    for name in &names {
        let selector = SheetSelector::Name(name.clone());
        let source = crate::read::geodata::geopackage::open(
            &path,
            Some(&selector),
            &ConversionCancellation::new(),
        )
        .unwrap();
        assert_eq!(source.batches.map(Result::unwrap).count(), 1);
    }
    assert_eq!(connections_opened(&path), 1);
}

#[test]
fn a_run_holds_the_state_of_the_sixty_four_databases_it_used_last() {
    let dir = tempfile::tempdir().unwrap();
    let paths: Vec<PathBuf> = (0..65).map(|i| dir.path().join(format!("db{i}"))).collect();
    let _shared = share_sqlite(&paths);
    assert!(paths.iter().all(|p| sqlite_is_shared(p)));
    let states: Vec<_> = paths.iter().map(|p| shared_for(p).unwrap()).collect();
    let held = |states: &[Arc<Shared>]| states.iter().filter(|s| Arc::strong_count(s) > 1).count();
    assert_eq!(held(&states), 64);
    assert_eq!(Arc::strong_count(&states[0]), 1);
    assert!(Arc::ptr_eq(&states[64], &shared_for(&paths[64]).unwrap()));
}

#[test]
fn dropping_the_run_unshares_its_databases() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gone.sqlite");
    drop(share_sqlite(std::slice::from_ref(&path)));
    assert!(!sqlite_is_shared(&path));
}
