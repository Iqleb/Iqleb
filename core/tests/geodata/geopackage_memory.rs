use std::path::Path;
use std::process::Command;

use iqleb_core::{convert, ConvertOptions, OutputFormat};
use rusqlite::{params, Connection};

const CHILD_ENV: &str = "IQLEB_GEOPACKAGE_CHILD";
const NAME: &str = "geodata::geopackage_memory::names_over_the_memory_budget_are_refused";

fn check(path: &Path) {
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..ConvertOptions::default()
    };
    let error = convert(path, &path.with_extension("csv"), &options, |_| {}).unwrap_err();
    assert!(error.to_string().contains("GeoPackage names"), "{error}");
}

#[test]
fn names_over_the_memory_budget_are_refused() {
    if let Some(path) = std::env::var_os(CHILD_ENV) {
        check(Path::new(&path));
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("layers.gpkg");
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        "CREATE TABLE places(id INTEGER);
         CREATE TABLE gpkg_contents(table_name TEXT, data_type TEXT);
         CREATE TABLE gpkg_geometry_columns(table_name TEXT, column_name TEXT, srs_id INTEGER);",
    )
    .unwrap();
    let column = "g".repeat(1 << 20);
    conn.execute(
        "INSERT INTO gpkg_geometry_columns VALUES ('places', ?1, 0)",
        params![column],
    )
    .unwrap();
    for _ in 0..200 {
        conn.execute(
            "INSERT INTO gpkg_contents VALUES ('places', 'features')",
            [],
        )
        .unwrap();
    }
    drop(conn);
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", NAME, "--nocapture"])
        .env(CHILD_ENV, &path)
        .env("IQLEB_MEMORY_BUDGET_MB", "128")
        .output()
        .unwrap();
    assert!(
        crate::common::passed_one_test(&output),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
