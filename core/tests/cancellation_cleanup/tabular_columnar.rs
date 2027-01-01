use std::fs::File;
use std::path::Path;

use apache_avro::types::Value;
use apache_avro::{Schema, Writer};
use iqleb_core::{ConvertOptions, OutputFormat};
use tempfile::TempDir;

use super::{converted, fixture_copy, sweep_every_route};

const ROWS: usize = 3000;

fn check(input: &Path) {
    let sweep = sweep_every_route(input, &ConvertOptions::default());
    println!("{}: {sweep:?}", input.display());
    assert!(
        !sweep.stopped_by_progress.is_empty(),
        "{}: no route was stopped from its progress callback",
        input.display()
    );
}

fn csv() -> String {
    let mut text = String::from("id,name\n");
    for index in 0..ROWS {
        text.push_str(&format!("{index},name{index}\n"));
    }
    text
}

fn check_converted(to: OutputFormat) {
    let dir = TempDir::new().unwrap();
    check(&converted(dir.path(), "in.csv", csv().as_bytes(), to));
}

#[test]
fn parquet_routes_clean_up() {
    check_converted(OutputFormat::Parquet);
}

#[test]
fn arrow_ipc_routes_clean_up() {
    check_converted(OutputFormat::Arrow);
}

#[test]
fn messagepack_routes_clean_up() {
    check_converted(OutputFormat::Msgpack);
}

#[test]
fn bson_routes_clean_up() {
    check_converted(OutputFormat::Bson);
}

#[test]
fn cbor_routes_clean_up() {
    check_converted(OutputFormat::Cbor);
}

#[test]
fn avro_routes_clean_up() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("in.avro");
    let schema = Schema::parse_str(
        r#"{"type":"record","name":"Row","fields":[{"name":"id","type":"long"}]}"#,
    )
    .unwrap();
    let mut writer = Writer::new(&schema, File::create(&path).unwrap()).unwrap();
    for index in 0..ROWS as i64 {
        writer
            .append_value(Value::Record(vec![("id".into(), Value::Long(index))]))
            .unwrap();
    }
    writer.flush().unwrap();
    drop(writer);
    check(&path);
}

#[test]
fn orc_routes_clean_up() {
    let dir = TempDir::new().unwrap();
    check(&fixture_copy(dir.path(), "orc-generated/mixed_us_zlib.orc"));
}

#[test]
fn sqlite_routes_clean_up() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("in.sqlite");
    let connection = rusqlite::Connection::open(&path).unwrap();
    connection
        .execute_batch(&format!(
            "CREATE TABLE t (id INTEGER); WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL \
             SELECT i + 1 FROM n WHERE i < {ROWS}) INSERT INTO t SELECT i FROM n;"
        ))
        .unwrap();
    drop(connection);
    check(&path);
}
