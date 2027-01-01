use iqleb_core::OutputFormat;

use crate::common::edge_cases::{refused, run};

const SCHEMA: &str = "CREATE TABLE gpkg_spatial_ref_sys (srs_name TEXT, srs_id INTEGER PRIMARY KEY, organization TEXT, organization_coordsys_id INTEGER, definition TEXT, description TEXT);
INSERT INTO gpkg_spatial_ref_sys VALUES ('WGS 84', 4326, 'EPSG', 4326, 'GEOGCS', NULL);
CREATE TABLE gpkg_contents (table_name TEXT PRIMARY KEY, data_type TEXT, identifier TEXT, description TEXT, last_change TEXT, min_x DOUBLE, min_y DOUBLE, max_x DOUBLE, max_y DOUBLE, srs_id INTEGER);
CREATE TABLE gpkg_geometry_columns (table_name TEXT, column_name TEXT, geometry_type_name TEXT, srs_id INTEGER, z TINYINT, m TINYINT);
CREATE TABLE places (geom BLOB, name TEXT);
INSERT INTO gpkg_contents (table_name, data_type, identifier, srs_id) VALUES ('places', 'features', 'places', 4326);
INSERT INTO gpkg_geometry_columns VALUES ('places', 'geom', 'GEOMETRY', 4326, 0, 0);";

fn point() -> Vec<u8> {
    let mut blob = b"GP\0\x01".to_vec();
    blob.extend_from_slice(&4326i32.to_le_bytes());
    blob.push(1);
    blob.extend_from_slice(&1u32.to_le_bytes());
    blob.extend_from_slice(&1.0f64.to_le_bytes());
    blob.extend_from_slice(&2.0f64.to_le_bytes());
    blob
}

fn database(geometry: &[u8], extra: &str) -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("build.gpkg");
    let connection = rusqlite::Connection::open(&path).unwrap();
    connection.execute_batch(SCHEMA).unwrap();
    connection
        .execute("INSERT INTO places VALUES (?1, 'x')", [geometry])
        .unwrap();
    connection.execute_batch(extra).unwrap();
    connection.close().unwrap();
    std::fs::read(path).unwrap()
}

fn assert_refused(bytes: &[u8]) {
    refused("case.gpkg", bytes, OutputFormat::Csv);
}

fn assert_convert_refused(bytes: &[u8]) {
    let outcome = run("case.gpkg", bytes, OutputFormat::Csv);
    assert!(outcome.converted.is_err());
}

fn settles(bytes: &[u8]) {
    run("case.gpkg", bytes, OutputFormat::Csv);
}

#[test]
fn a_whole_database_converts_one_row() {
    let outcome = run("case.gpkg", &database(&point(), ""), OutputFormat::Csv);
    assert_eq!(outcome.converted.unwrap().rows, 1);
}

#[test]
fn truncated_databases_are_refused() {
    let whole = database(&point(), "");
    for length in [0, 1, 15, 16, 99, 100, 512, whole.len() / 2, whole.len() - 1] {
        assert_refused(&whole[..length]);
    }
}

#[test]
fn foreign_and_garbage_content_is_refused() {
    let hostile: [&[u8]; 4] = [
        b"plain words\n",
        b"PK\x03\x04\x14\x00\x00\x00",
        b"SQLite format 3\0",
        &[0xFF; 4096],
    ];
    for bytes in hostile {
        assert_refused(bytes);
    }
}

#[test]
fn a_damaged_database_header_returns_a_clean_result() {
    let whole = database(&point(), "");
    for at in [16, 18, 20, 28, 32, 36, 44, 56, 100, 103, 105] {
        for value in [0x00, 0xFF] {
            let mut bytes = whole.clone();
            bytes[at] = value;
            bytes[at + 1] = value;
            settles(&bytes);
        }
    }
}

#[test]
fn missing_catalogue_tables_are_refused() {
    for table in ["gpkg_contents", "gpkg_geometry_columns"] {
        assert_convert_refused(&database(&point(), &format!("DROP TABLE {table}")));
    }
}

#[test]
fn a_catalogue_that_names_nothing_usable_is_refused() {
    for change in [
        "DELETE FROM gpkg_contents",
        "DROP TABLE places",
        "UPDATE gpkg_geometry_columns SET column_name = 'absent'",
    ] {
        assert_convert_refused(&database(&point(), change));
    }
}

#[test]
fn damaged_geometry_blobs_are_refused() {
    let whole = point();
    for length in 1..whole.len() {
        assert_convert_refused(&database(&whole[..length], ""));
    }
    let mut magic = whole.clone();
    magic[0] = b'X';
    assert_convert_refused(&database(&magic, ""));
    let mut order = whole.clone();
    order[8] = 7;
    assert_convert_refused(&database(&order, ""));
}

#[test]
fn impossible_geometry_counts_are_refused() {
    for kind in [2u32, 3, 4, 5, 6, 7] {
        for count in [u32::MAX, i32::MAX as u32, 1 << 24] {
            let mut blob = point()[..9].to_vec();
            blob.extend_from_slice(&kind.to_le_bytes());
            blob.extend_from_slice(&count.to_le_bytes());
            assert_convert_refused(&database(&blob, ""));
        }
    }
}

#[test]
fn deeply_nested_geometry_collections_are_refused() {
    let mut blob = point()[..8].to_vec();
    for _ in 0..10_000 {
        blob.push(1);
        blob.extend_from_slice(&7u32.to_le_bytes());
        blob.extend_from_slice(&1u32.to_le_bytes());
    }
    assert_convert_refused(&database(&blob, ""));
}

#[test]
fn non_finite_coordinates_return_a_clean_result() {
    for value in [f64::NAN, f64::INFINITY] {
        let mut blob = point();
        blob[13..21].copy_from_slice(&value.to_le_bytes());
        settles(&database(&blob, ""));
    }
}
