use std::path::Path;

use rusqlite::{params, Connection};

use super::{catalog, open, read_catalog, resolve, table_names, Names, MATCH_STEPS, NAME_COPIES};
use crate::cancel::ConversionCancellation;
use crate::format::SheetSelector;
use crate::read::geodata::CRS_KEY;
use crate::read::guard::Budget;
use crate::read::sqlite::share_sqlite;
use crate::IqlebError;

fn database(rows: usize, column: &str) -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE places(id INTEGER);
         CREATE TABLE gpkg_contents(table_name TEXT, data_type TEXT);
         CREATE TABLE gpkg_geometry_columns(table_name TEXT, column_name TEXT, srs_id INTEGER);",
    )
    .unwrap();
    conn.execute(
        "INSERT INTO gpkg_geometry_columns VALUES ('places', ?1, 0)",
        params![column],
    )
    .unwrap();
    for _ in 0..rows {
        conn.execute(
            "INSERT INTO gpkg_contents VALUES ('places', 'features')",
            [],
        )
        .unwrap();
    }
    conn
}

fn charged(rows: usize, column: &str, limit: u64) -> (Option<usize>, u64) {
    let mut names = Names::new(Budget::new(Path::new("a.gpkg"), limit));
    let found = catalog(&database(rows, column), &mut names);
    assert_eq!(found.is_err(), names.refused.is_some());
    if let Some(error) = &names.refused {
        assert!(error.to_string().contains("GeoPackage names"), "{error}");
    }
    (
        found.ok().map(|found| found.features.len()),
        names.budget.used(),
    )
}

#[test]
fn the_names_held_are_charged_in_step_with_the_rows() {
    let base = charged(0, "geom", u64::MAX).1;
    let (found, small) = charged(10, "geom", u64::MAX);
    assert_eq!(found, Some(10));
    let (found, large) = charged(80, "geom", u64::MAX);
    assert_eq!(found, Some(80));
    assert_eq!(small - base, 10 * NAME_COPIES * 10);
    assert_eq!(large - base, 8 * (small - base));
}

#[test]
fn names_over_the_budget_are_refused_before_they_are_copied() {
    let column = "g".repeat(10_000);
    for rows in [100, 800] {
        let (found, used) = charged(rows, &column, 200_000);
        assert_eq!(found, None);
        assert!(used <= 200_000);
    }
    assert_eq!(charged(0, &column, 10_000).0, None);
}

fn charged_after(statement: &str) -> u64 {
    let conn = database(0, "geom");
    conn.execute_batch(statement).unwrap();
    let mut names = Names::new(Budget::new(Path::new("a.gpkg"), u64::MAX));
    catalog(&conn, &mut names).unwrap();
    names.budget.used()
}

#[test]
fn every_name_that_is_held_is_charged() {
    let base = charged_after("");
    let name = "t".repeat(1_000);
    let table = format!("CREATE TABLE {name}(id INTEGER)");
    assert_eq!(charged_after(&table) - base, NAME_COPIES * 1_000);
    let column = format!("INSERT INTO gpkg_geometry_columns VALUES ('{name}', 'geom', 0)");
    assert_eq!(charged_after(&column) - base, NAME_COPIES * 1_004);
}

fn database_of(tables: usize) -> Connection {
    let conn = database(0, "geom");
    conn.execute_batch("DELETE FROM gpkg_geometry_columns")
        .unwrap();
    for index in 0..tables {
        let name = format!("layer{index}");
        conn.execute_batch(&format!(
            "CREATE TABLE {name}(id INTEGER);
             INSERT INTO gpkg_geometry_columns VALUES ('{name}', 'geom', 0);
             INSERT INTO gpkg_contents VALUES ('{name}', 'features');"
        ))
        .unwrap();
    }
    conn
}

fn matching_steps(tables: usize) -> usize {
    let conn = database_of(tables);
    let mut names = Names::new(Budget::new(Path::new("a.gpkg"), u64::MAX));
    MATCH_STEPS.with(|steps| steps.set(0));
    assert_eq!(catalog(&conn, &mut names).unwrap().features.len(), tables);
    MATCH_STEPS.with(std::cell::Cell::get)
}

#[test]
fn catalog_work_grows_in_step_with_the_file() {
    let small = matching_steps(50);
    let large = matching_steps(400);
    assert!(small >= 50);
    assert!(large <= 8 * small + 8, "{small} then {large}");
}

#[test]
fn the_first_geometry_column_of_a_table_is_used_in_any_letter_case() {
    let conn = database(0, "geom");
    conn.execute_batch(
        "DELETE FROM gpkg_geometry_columns;
         INSERT INTO gpkg_geometry_columns VALUES ('PLACES', 'first', 0);
         INSERT INTO gpkg_geometry_columns VALUES ('places', 'second', 1);
         INSERT INTO gpkg_contents VALUES ('Places', 'features');",
    )
    .unwrap();
    let mut names = Names::new(Budget::new(Path::new("a.gpkg"), u64::MAX));
    let found = catalog(&conn, &mut names).unwrap();
    let held: Vec<_> = found
        .features
        .iter()
        .map(|feature| {
            (
                feature.table.as_str(),
                feature.column.as_str(),
                feature.srs_id,
            )
        })
        .collect();
    assert_eq!(held, [("Places", "first", 0)]);
}

fn steps_to_choose_every_table(tables: usize, files_ahead: usize) -> usize {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("layers.gpkg");
    database_of(tables)
        .execute("VACUUM INTO ?1", [path.to_str().unwrap()])
        .unwrap();
    let mut run: Vec<_> = (0..files_ahead)
        .map(|index| dir.path().join(format!("ahead{index}.gpkg")))
        .collect();
    run.push(path.clone());
    let _shared = share_sqlite(&run);
    MATCH_STEPS.with(|steps| steps.set(0));
    for index in 0..tables {
        let name = format!("layer{index}");
        let selector = SheetSelector::Name(name.clone());
        assert_eq!(resolve(&path, Some(&selector)).unwrap(), name);
    }
    MATCH_STEPS.with(std::cell::Cell::get)
}

#[test]
fn choosing_every_table_of_a_shared_file_grows_in_step_with_the_file() {
    for files_ahead in [0, 64] {
        let small = steps_to_choose_every_table(20, files_ahead);
        let large = steps_to_choose_every_table(160, files_ahead);
        assert!(small >= 20);
        assert!(
            large <= 8 * small + 8,
            "{files_ahead}: {small} then {large}"
        );
    }
}

#[test]
fn every_job_of_a_shared_file_is_charged_the_same_for_the_names() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("layers.gpkg");
    database_of(3)
        .execute("VACUUM INTO ?1", [path.to_str().unwrap()])
        .unwrap();
    let _shared = share_sqlite(std::slice::from_ref(&path));
    let charges: Vec<u64> = (0..3)
        .map(|_| {
            let budget = Budget::new(&path, u64::MAX);
            read_catalog(&path, &budget, &ConversionCancellation::new()).unwrap();
            budget.used()
        })
        .collect();
    assert!(charges[0] > 0);
    assert_eq!(charges, [charges[0]; 3]);
}

const REFERENCE_SYSTEMS: &str = "CREATE TABLE gpkg_spatial_ref_sys(
    srs_name TEXT, srs_id, organization TEXT, organization_coordsys_id INTEGER, definition TEXT);";

fn layered_file(path: &Path, tables: usize, statements: &str) {
    let conn = database_of(tables);
    conn.execute_batch(REFERENCE_SYSTEMS).unwrap();
    for index in 0..tables {
        conn.execute_batch(&format!("ALTER TABLE layer{index} ADD COLUMN geom BLOB"))
            .unwrap();
    }
    conn.execute_batch(statements).unwrap();
    conn.execute("VACUUM INTO ?1", [path.to_str().unwrap()])
        .unwrap();
}

fn crs_of(path: &Path, table: &str) -> Result<String, String> {
    let selector = SheetSelector::Name(table.to_owned());
    let source = open(path, Some(&selector), &ConversionCancellation::new())
        .map_err(|error| error.to_string())?;
    let crs = source.schema.field(0).metadata()[CRS_KEY].clone();
    assert!(source.batches.map(Result::unwrap).count() <= 1);
    Ok(crs)
}

fn steps_to_read_every_reference_system(tables: usize) -> usize {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("layers.gpkg");
    let mut statements = String::new();
    for index in 0..tables {
        let id = index + 1;
        statements.push_str(&format!(
            "UPDATE gpkg_geometry_columns SET srs_id = {id} WHERE table_name = 'layer{index}';
             INSERT INTO gpkg_spatial_ref_sys VALUES ('n', {id}, 'epsg', {id}, 'd');"
        ));
    }
    layered_file(&path, tables, &statements);
    let _shared = share_sqlite(std::slice::from_ref(&path));
    MATCH_STEPS.with(|steps| steps.set(0));
    for index in 0..tables {
        let crs = crs_of(&path, &format!("layer{index}")).unwrap();
        assert_eq!(crs, format!("EPSG:{}", index + 1));
    }
    MATCH_STEPS.with(std::cell::Cell::get)
}

#[test]
fn reading_the_reference_system_of_every_table_grows_in_step_with_the_file() {
    let small = steps_to_read_every_reference_system(20);
    let large = steps_to_read_every_reference_system(160);
    assert!(small >= 20);
    assert!(large <= 8 * small + 8, "{small} then {large}");
}

#[test]
fn a_reference_system_is_found_and_refused_as_by_one_lookup_each() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("systems.gpkg");
    layered_file(
        &path,
        6,
        "UPDATE gpkg_geometry_columns SET srs_id = 7 WHERE table_name = 'layer1';
         UPDATE gpkg_geometry_columns SET srs_id = 8 WHERE table_name = 'layer2';
         UPDATE gpkg_geometry_columns SET srs_id = 9 WHERE table_name = 'layer3';
         UPDATE gpkg_geometry_columns SET srs_id = 10 WHERE table_name = 'layer4';
         UPDATE gpkg_geometry_columns SET srs_id = -1 WHERE table_name = 'layer5';
         INSERT INTO gpkg_spatial_ref_sys VALUES ('first', 7, 'none', 0, 'undefined');
         INSERT INTO gpkg_spatial_ref_sys VALUES ('second', 7, 'epsg', 7, 'd');
         INSERT INTO gpkg_spatial_ref_sys VALUES ('real', 8.0, NULL, NULL, 'WKT');
         INSERT INTO gpkg_spatial_ref_sys VALUES ('broken', 9, 'epsg', 'x', 'd');",
    );
    let _shared = share_sqlite(std::slice::from_ref(&path));
    for _ in 0..2 {
        assert_eq!(crs_of(&path, "layer1").unwrap(), "first");
        assert_eq!(crs_of(&path, "layer2").unwrap(), "WKT");
        let broken = crs_of(&path, "layer3").unwrap_err();
        assert!(broken.contains("organization_coordsys_id"), "{broken}");
        let missing = crs_of(&path, "layer4").unwrap_err();
        assert!(missing.contains("does not hold"), "{missing}");
        assert_eq!(crs_of(&path, "layer5").unwrap(), "undefined");
    }
}

#[test]
fn every_job_of_a_shared_file_is_charged_the_same_for_the_reference_systems() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("layers.gpkg");
    layered_file(
        &path,
        3,
        "UPDATE gpkg_geometry_columns SET srs_id = 7;
         INSERT INTO gpkg_spatial_ref_sys VALUES ('n', 7, 'epsg', 7, 'd');",
    );
    let _shared = share_sqlite(std::slice::from_ref(&path));
    let listed = read_catalog(
        &path,
        &Budget::new(&path, u64::MAX),
        &ConversionCancellation::new(),
    )
    .unwrap();
    let charges: Vec<u64> = (0..3)
        .map(|_| {
            let budget = Budget::new(&path, u64::MAX);
            listed
                .systems(&path, &budget, &ConversionCancellation::new())
                .unwrap();
            budget.used()
        })
        .collect();
    assert_eq!(charges, [NAME_COPIES * 6; 3]);
}

#[test]
fn reference_systems_must_be_a_table() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("systems.gpkg");
    layered_file(
        &path,
        1,
        "UPDATE gpkg_geometry_columns SET srs_id = 7;
         ALTER TABLE gpkg_spatial_ref_sys RENAME TO systems;
         INSERT INTO systems VALUES ('n', 7, 'epsg', 7, 'd');
         CREATE VIEW gpkg_spatial_ref_sys AS SELECT * FROM systems;",
    );
    let refused = crs_of(&path, "layer0").unwrap_err();
    assert!(
        refused.contains("it has no gpkg_spatial_ref_sys table"),
        "{refused}"
    );
}

#[test]
fn core_lists_must_be_tables() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE places(id INTEGER);
         CREATE TABLE gpkg_contents(table_name TEXT, data_type TEXT);
         CREATE VIRTUAL TABLE gpkg_geometry_columns USING fts5(table_name, column_name, srs_id);
         INSERT INTO gpkg_geometry_columns VALUES ('places', 'geom', 0);
         INSERT INTO gpkg_contents VALUES ('places', 'features');",
    )
    .unwrap();
    let mut names = Names::new(Budget::new(Path::new("a.gpkg"), u64::MAX));
    let found = catalog(&conn, &mut names).unwrap();
    assert!(found.features.is_empty());
    assert_eq!(found.unreadable_features, 1);
}

#[test]
fn a_cancelled_catalog_read_stops_and_is_not_kept() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("layers.gpkg");
    layered_file(
        &path,
        2_000,
        "UPDATE gpkg_geometry_columns SET srs_id = 7;
         INSERT INTO gpkg_spatial_ref_sys VALUES ('n', 7, 'epsg', 7, 'd');",
    );
    let _shared = share_sqlite(std::slice::from_ref(&path));
    let budget = Budget::new(&path, u64::MAX);
    let going = ConversionCancellation::new();
    let cancelled = ConversionCancellation::new();
    cancelled.cancel();
    let error = read_catalog(&path, &budget, &cancelled).err().unwrap();
    assert!(matches!(error, IqlebError::Cancelled { .. }), "{error}");
    let listed = read_catalog(&path, &budget, &going).unwrap();
    let error = listed.systems(&path, &budget, &cancelled).err().unwrap();
    assert!(matches!(error, IqlebError::Cancelled { .. }), "{error}");
    let systems = listed.systems(&path, &budget, &going).unwrap();
    assert_eq!(systems.texts[&7].as_ref().unwrap(), "EPSG:7");
}

const PLACES: &str = "CREATE TABLE places(id INTEGER);
    CREATE TABLE gpkg_contents(table_name TEXT, data_type TEXT);
    CREATE TABLE gpkg_geometry_columns(table_name TEXT, column_name TEXT, srs_id INTEGER);";

fn listed_after(filler: &str, rows: usize) -> Result<Vec<String>, String> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("places.gpkg");
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(&format!(
        "{PLACES}
         WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {rows})
         INSERT INTO {filler} FROM n;
         INSERT INTO gpkg_geometry_columns VALUES ('places', 'geom', 0);
         INSERT INTO gpkg_contents VALUES ('places', 'features');"
    ))
    .unwrap();
    drop(conn);
    let listed = table_names(&path)
        .map(|sheets| sheets.into_iter().map(|sheet| sheet.name).collect())
        .map_err(|error| error.to_string());
    if let Err(message) = &listed {
        let error = open(&path, None, &ConversionCancellation::new())
            .err()
            .unwrap();
        assert_eq!(&error.to_string(), message);
    }
    listed
}

const FILLERS: [(&str, &str); 2] = [
    (
        "gpkg_contents",
        "gpkg_contents SELECT 'gone' || i, 'features'",
    ),
    (
        "gpkg_geometry_columns",
        "gpkg_geometry_columns SELECT 'gone' || i, 'geom', 0",
    ),
];

#[test]
fn a_catalog_table_with_too_many_rows_is_refused_by_name() {
    for (table, filler) in FILLERS {
        let message = listed_after(filler, 60_000).unwrap_err();
        assert!(
            message.contains(&format!(
                "its {table} table lists more than 60,000 entries, and Iqleb reads at most 60,000"
            )),
            "{message}"
        );
    }
}

#[test]
fn a_catalog_table_with_as_many_rows_as_are_read_is_listed_whole() {
    for (table, filler) in FILLERS {
        assert_eq!(listed_after(filler, 59_999).unwrap(), ["places"], "{table}");
    }
}
