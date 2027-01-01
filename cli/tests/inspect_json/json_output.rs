use super::CSV;
use crate::common::{
    inspect_json, run_between, run_on, run_on_two, stderr_of, stdout_of, write_file,
};

#[test]
fn inspect_json_emits_a_single_parseable_object() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = write_file(dir.path(), "data.csv", CSV);

    let value = inspect_json(&input);

    assert_eq!(value["format"], "csv");
    assert_eq!(value["rowCount"], 2);
    let columns = value["columns"].as_array().expect("columns array");
    assert_eq!(columns.len(), 3);
    assert_eq!(columns[0]["name"], "id");
    assert_eq!(columns[0]["type"], "integer");
    assert_eq!(columns[0]["arrowType"], "Int64");
    assert_eq!(columns[2]["type"], "float");
    assert_eq!(columns[2]["arrowType"], "Float64");
    assert!(value["sheetNames"].as_array().unwrap().is_empty());
    assert_eq!(value["sample"].as_array().unwrap().len(), 2);
}

#[test]
fn inspect_without_json_stays_human_readable() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = write_file(dir.path(), "data.csv", CSV);

    let output = run_on(&["inspect"], &input);

    assert!(output.status.success());
    let stdout = stdout_of(&output);
    assert!(stdout.contains("format:"), "human output: {stdout}");
    assert!(serde_json::from_str::<serde_json::Value>(&stdout).is_err());
}

#[test]
fn inspect_json_reports_binary_columns_and_tagged_samples() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = dir.path().join("blobs.sqlite");
    let connection = rusqlite::Connection::open(&input).expect("create SQLite fixture");
    connection
        .execute_batch(
            "CREATE TABLE blobs (payload BLOB);
             INSERT INTO blobs VALUES (X'00FF61');
             INSERT INTO blobs VALUES (X'');
             INSERT INTO blobs VALUES (NULL);",
        )
        .expect("populate SQLite fixture");
    connection.close().expect("close SQLite fixture");

    let value = inspect_json(&input);

    assert_eq!(value["columns"][0]["type"], "binary");
    assert_eq!(value["sample"][0][0], "base64:AP9h");
    assert_eq!(value["sample"][1][0], "base64:");
    assert!(value["sample"][2][0].is_null());
    assert_eq!(value["columns"][0]["stats"]["nullCount"], 1);
    assert!(value["columns"][0]["stats"]["min"].is_null());
    assert!(value["columns"][0]["stats"]["distinct"].is_null());
}

#[test]
fn inspect_json_reads_back_every_binary_output() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = write_file(dir.path(), "data.csv", CSV);

    for to in ["parquet", "arrow", "xlsx"] {
        let output = run_on(&["convert", "--to", to], &input);
        assert!(output.status.success(), "{to}: {}", stderr_of(&output));
        let out_path = dir.path().join(format!("data.{to}"));
        let value = inspect_json(&out_path);

        assert_eq!(value["format"], to, "{to} format");
        assert_eq!(value["rowCount"], 2, "{to} row count");
        let names: Vec<&str> = value["columns"]
            .as_array()
            .expect("columns array")
            .iter()
            .map(|c| c["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["id", "name", "score"], "{to} schema");
        assert_eq!(
            value["columns"][0]["stats"]["max"], "2",
            "{to} statistics survive the round trip"
        );
        assert_eq!(
            value["statsScope"]["source"],
            if to == "parquet" { "metadata" } else { "scan" },
            "{to} statistics source"
        );

        let sheets = value["sheetNames"].as_array().expect("sheetNames array");
        if to == "xlsx" {
            assert!(!sheets.is_empty(), "a workbook must report its sheet names");
        } else {
            assert!(sheets.is_empty(), "{to} has no sheets to report");
        }
    }
}

#[test]
fn verify_flag_reports_success_on_a_good_conversion() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = write_file(dir.path(), "data.csv", CSV);
    let out_path = dir.path().join("data.parquet");

    let output = run_on(&["convert", "--verify", "--to", "parquet"], &input);

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert!(out_path.is_file());
    let stdout = stdout_of(&output);
    assert!(stdout.contains("verified"), "stdout: {stdout}");
}

#[test]
fn inspect_json_still_carries_the_raw_cell_values() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = write_file(dir.path(), "cells.csv", "id,code\n1,\" \"\n");

    let value = inspect_json(&input);
    assert_eq!(value["columns"][1]["stats"]["min"], " ");
    assert_eq!(value["sample"][0][1], " ");
}

#[test]
fn a_json_object_holding_only_scalars_is_refused_naming_the_array_everywhere() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = write_file(dir.path(), "c.json", r#"{"c":["x","y","z"]}"#);
    let named = "the array under key 'c' holds a string at record 1 rather than an object";

    let inspected = run_on(&["inspect"], &input);
    assert!(stderr_of(&inspected).contains(named));

    let converted = run_between(&["convert"], &input, &["--to", "csv", "-o", "-"]);
    assert!(stderr_of(&converted).contains(named));

    let reported = run_on_two(
        &["convert", "--json", "--to", "csv", "-o"],
        dir.path().join("out.csv"),
        &input,
    );
    let report: serde_json::Value =
        serde_json::from_slice(&reported.stdout).expect("stdout should be valid JSON");
    assert!(report["results"][0]["errorFields"]["detail"]
        .as_str()
        .expect("detail")
        .contains(named));
}
